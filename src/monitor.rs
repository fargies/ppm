/*
 ** Copyright (C) 2025 Sylvain Fargier
 **
 ** This software is provided 'as-is', without any express or implied
 ** warranty.  In no event will the authors be held liable for any damages
 ** arising from the use of this software.
 **
 ** Permission is granted to anyone to use this software for any purpose,
 ** including commercial applications, and to alter it and redistribute it
 ** freely, subject to the following restrictions:
 **
 ** 1. The origin of this software must not be misrepresented; you must not
 **    claim that you wrote the original software. If you use this software
 **    in a product, an acknowledgment in the product documentation would be
 **    appreciated but is not required.
 ** 2. Altered source versions must be plainly marked as such, and must not be
 **    misrepresented as being the original software.
 ** 3. This notice may not be removed or altered from any source distribution.
 **
 ** Created on: 2025-12-23T09:13:19
 ** Author: Sylvain Fargier <fargier.sylvain@gmail.com>
 */

use anyhow::Result;
use dashmap::DashMap;
use serde::{Deserialize, Serialize};
use std::{
    process::Stdio,
    sync::{Arc, Mutex},
    time::Duration,
};

use crate::{
    monitor::{
        fs_watcher::FsWatcherTrait, logger::Logger, port_listener::PortListener,
        scheduler::SchedulerEvent,
    },
    service::{Info, Service, ServiceId, Stats, Status},
    utils::{
        self, OptionBoxTrait,
        libc::{getpgid, getpid, gettid, setsid, waitpid},
        monotonic::Instant,
        serializers::{human, instant::RefTimePoint},
        signal::{SIGALRM, SIGCHLD, SIGHUP, SIGINT, SIGTERM, Signal, SignalSet, Timer},
    },
};

#[cfg(target_os = "linux")]
use crate::utils::libc::set_child_subreaper;

mod sysinfo;
use sysinfo::Sysinfo;

pub mod scheduler;
use scheduler::Scheduler;

pub mod fs_watcher;
use fs_watcher::Watcher;

pub mod logger;

pub mod port_listener;

#[derive(Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Monitor {
    #[serde(with = "human::duration")]
    pub stats_interval: std::time::Duration,
    #[serde(with = "human::duration")]
    pub restart_interval: std::time::Duration,
    #[serde(with = "human::duration")]
    pub watch_restart_delay: std::time::Duration,
    #[serde(with = "human::duration")]
    pub clock_check_interval: std::time::Duration,
    #[serde(with = "utils::serializers::service_dashmap")]
    pub services: DashMap<ServiceId, Arc<Service>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logger: Option<Box<Logger>>,
    #[serde(skip)]
    pub scheduler: Scheduler,
    #[serde(skip)]
    watcher: Mutex<Option<Box<Watcher>>>,
    #[serde(skip)]
    listener: Mutex<Option<Box<PortListener>>>,
    #[serde(skip)]
    sysinfo: Mutex<Option<Sysinfo>>,
    #[serde(skip)]
    _stats: Mutex<Arc<Stats>>,
    #[serde(skip)]
    start_time: Instant,
    #[serde(skip)]
    tid: Mutex<Option<libc::pthread_t>>,
}

impl Default for Monitor {
    fn default() -> Self {
        Self {
            stats_interval: Duration::from_secs(10),
            restart_interval: Duration::from_secs(1),
            watch_restart_delay: Duration::from_secs(3),
            clock_check_interval: Duration::from_hours(1),
            services: Default::default(),
            logger: Default::default(),
            scheduler: Default::default(),
            watcher: Default::default(),
            listener: Default::default(),
            sysinfo: Mutex::new(Sysinfo::new().ok()),
            _stats: Default::default(),
            start_time: Instant::now(),
            tid: Default::default(),
        }
    }
}

impl Monitor {
    #[inline]
    pub fn new() -> Arc<Self> {
        Arc::default()
    }

    #[tracing::instrument()]
    pub fn init() -> Result<()> {
        // block signal before spawning threads to apply mask to all threads
        (SignalSet::default() + SIGALRM + SIGCHLD + SIGTERM + SIGINT).block()?;

        if std::env::var("PPM_NO_SESSION").is_ok_and(|v| !v.is_empty()) {
            tracing::info!("ppm session disabled");
        } else {
            let pid = getpid();
            if pid != getpgid(pid)
                && let Err(err) = setsid()
            {
                tracing::error!(?err, "setsid failed");
            }
        }
        #[cfg(target_os = "linux")]
        {
            if let Err(err) = set_child_subreaper(getpid()) {
                tracing::error!(?err, "failed to set child-subreaper");
            }
        }
        Ok(())
    }

    pub fn on_sigchld(&self) -> usize {
        self.waitpid(-1)
    }

    #[tracing::instrument(level = "TRACE", skip(self), ret)]
    fn waitpid(&self, pid: libc::pid_t) -> usize {
        let mut count = 0;
        while let Some((pid, status)) = waitpid(pid, false) {
            count += 1;
            if let Some(service) = self.find_by_pid(pid) {
                let _span =
                    tracing::info_span!("waitpid", name = service.name, id = service.id).entered();

                let is_crashed = matches!(service.set_terminated(pid, status), Status::Crashed);
                let throttle = service.update_throttle(self.uptime_slices(&service), is_crashed);
                if is_crashed {
                    self.scheduler.enqueue(SchedulerEvent::ServiceRestart {
                        id: service.id,
                        instant: self.next_restart(&service.info(), throttle),
                    });
                } else if service.listen.is_some() {
                    /* enable port-watch only on proper termination */
                    self.set_portwatch_enabled(&service.id, true);
                }
            } else {
                tracing::warn!(pid, "unknown process");
            }
        }
        count
    }

    fn next_restart(&self, info: &Info, throttle: usize) -> Instant {
        info.end_time.unwrap_or_else(Instant::now) + self.restart_interval * throttle as u32
    }

    /// Service uptime in [Monitor::restart_interval] slices
    fn uptime_slices(&self, service: &Service) -> usize {
        service
            .info()
            .uptime()
            .unwrap_or_default()
            .div_duration_f32(self.restart_interval)
            .floor() as usize
    }

    #[tracing::instrument(skip(self))]
    pub fn process(self: &Arc<Self>) {
        for event in self.scheduler.iter() {
            match event {
                SchedulerEvent::ServiceRestart { id, .. }
                | SchedulerEvent::FsWatchServiceRestart { id, .. }
                | SchedulerEvent::ServiceSchedule { id, .. }
                | SchedulerEvent::PortWatchServiceStart { id, .. } => {
                    if let Some(service) = self.get(&id) {
                        if service.info().active {
                            if matches!(event, SchedulerEvent::PortWatchServiceStart { .. }) {
                                self.set_portwatch_enabled(&id, false);

                                if service.info().pid.is_some() {
                                    tracing::debug!(id, "service already running, event ignored");
                                    /* do not restart */
                                    continue;
                                }
                            }
                            self.remove_fswatch(&service.id);
                            service.restart(self.logger.as_opt(), self.make_stdin(&service));
                            self.add_watch(&service)
                                .unwrap_or_else(|err| tracing::error!(?err, "watcher failure"));
                            /* will reschedule only if needed */
                            self.scheduler.reschedule(&service);
                        } else {
                            tracing::warn!(id, ?event, "not restarting inactive service");
                        }
                    } else {
                        tracing::warn!(id, "unknown service");
                    }
                }
                mut s @ SchedulerEvent::Sysinfo { .. } => {
                    self.update_sysinfo();
                    s.reschedule(self.stats_interval);
                    self.scheduler.enqueue(s);
                }
                mut s @ SchedulerEvent::ClockCheck { .. } => {
                    if !RefTimePoint::check(None) {
                        tracing::info!("refreshing scheduler");
                        self.scheduler.refresh();
                    }
                    s.reschedule(self.clock_check_interval);
                    self.scheduler.enqueue(s);
                }
            }
        }
    }

    pub fn run(self: &Arc<Self>) -> Result<()> {
        let _span = tracing::info_span!(parent: None, "monitor").entered();
        let sigset = SignalSet::default() + SIGALRM + SIGCHLD + SIGTERM + SIGHUP + SIGINT;
        for sig in &sigset {
            sig.set_handler(guard_sighandler)?;
        }
        let blocked = sigset.block()?;
        let _ondrop = utils::OnDrop::new(|| {
            self.tid.lock().unwrap().take();
            /* watcher and listener may continue to emit SIGALRM */
            self.watcher.lock().unwrap().take();
            self.listener.lock().unwrap().take();

            /* clear pending signals before restoring mask */
            if let pending = SignalSet::pending()
                && sigset.iter().any(|s| pending.contains(s))
            {
                let _ = sigset.wait();
            }
            blocked.restore().unwrap();
        });

        self.scheduler.clear();
        self.scheduler.enqueue(SchedulerEvent::Sysinfo {
            instant: Instant::now() + self.stats_interval,
        });
        self.scheduler.enqueue(SchedulerEvent::ClockCheck {
            instant: Instant::now() + self.clock_check_interval,
        });
        for srv in self.services.iter().filter(|srv| srv.info().active) {
            self.inject(&srv);
        }

        *self.tid.lock().unwrap() = Some(gettid());

        let mut timer = Timer::new(Duration::from_millis(1), false);
        timer.start()?;
        drop(_span);

        loop {
            let _span = tracing::info_span!(parent: None, "monitor").entered();

            if let Some(duration) = self.scheduler.peek() {
                tracing::debug!(?duration, "sleeping for");
                timer.set_duration(duration.max(Duration::from_millis(1)));
                timer.start()?;
            }

            match sigset.wait()? {
                SIGALRM => {
                    tracing::trace!("processing events");
                    self.process();
                }
                SIGHUP => {
                    tracing::info!("refreshing scheduler");
                    RefTimePoint::check(None);
                    self.scheduler.refresh();
                }
                SIGCHLD => {
                    self.on_sigchld();
                }
                signal @ (SIGTERM | SIGINT) => {
                    tracing::info!("termination requested ({:?})", signal);
                    for service in self.services.iter() {
                        service.stop();
                    }
                    tracing::info!("terminated ({:?})", signal);
                    return Ok(());
                }
                signal => {
                    tracing::warn!(?signal, "unhandled signal");
                    return Err(anyhow::format_err!("unknown signal: {signal:?}"));
                }
            }
        }
    }

    pub fn find_by_pid(&self, pid: libc::pid_t) -> Option<Arc<Service>> {
        self.services
            .iter()
            .find(|x| x.info().pid.is_some_and(|x| x == pid))
            .map(|x| Arc::clone(&x))
    }

    pub fn find_by_name(&self, name: &String) -> Option<Arc<Service>> {
        self.services
            .iter()
            .find(|x| &x.name == name)
            .map(|x| Arc::clone(&x))
    }

    pub fn get(&self, id: &ServiceId) -> Option<Arc<Service>> {
        self.services.get(id).map(|x| Arc::clone(&x))
    }

    pub fn insert(self: &Arc<Self>, service: Service) -> Arc<Service> {
        let id = service.id;
        let service = Arc::new(service);
        self.services.insert(id, Arc::clone(&service));

        if self.is_running() && service.info().active && self.inject(&service) {
            self.wake();
        }

        service
    }

    /// Inject service in the scheduler
    ///
    /// Returns true if scheduler notifies that main thread should be awaken
    fn inject(self: &Arc<Self>, service: &Arc<Service>) -> bool {
        let (watch, wake) = if service.schedule.is_some() {
            (true, self.scheduler.reschedule(service))
        } else if service.listen.is_none() && service.info().status != Status::Running {
            (
                false,
                self.scheduler.enqueue(SchedulerEvent::ServiceRestart {
                    id: service.id,
                    instant: Instant::now(),
                }),
            )
        } else {
            (true, false)
        };

        if watch {
            self.add_watch(service)
                .unwrap_or_else(|err| tracing::error!(?err, "watcher failure"));
        }
        wake
    }

    /// Schedule a service restart
    ///
    /// - Service is restarted by the [Monitor] enforcing rules such as child
    ///   subreapers.
    /// - Scheduled service will still be executed (in addition to being rescheduled).
    ///   use [reschedule] to activate but not run.
    pub fn restart(&self, service: &Service) {
        service.set_active(true);
        let mut wake = self.scheduler.enqueue(SchedulerEvent::ServiceRestart {
            id: service.id,
            instant: Instant::now(),
        });
        /* exclusive reschedule from now, will not trigger right-away */
        wake |= self.scheduler.reschedule(service);
        if wake {
            self.wake();
        }
    }

    /// Stop and deactivate a service
    pub fn stop(&self, service: &Service) {
        service.set_active(false);
        if service.watch.is_some() {
            self.remove_fswatch(&service.id);
        }
        if service.listen.is_some() {
            self.remove_portwatch(&service.id);
        }
        /* don't wake, worst case there'll be a spurious wakeup */
        self.scheduler.remove(&service.id);
        service.stop();
        service.update_throttle(self.uptime_slices(service), false);
    }

    /// Reschedule a service
    ///
    /// Reactivates and schedules a scheduled service
    pub fn reschedule(self: &Arc<Self>, service: &Service) {
        service.set_active(true);
        /* exclusive reschedule from now, will not trigger right-away */
        if self.scheduler.reschedule(service) {
            self.wake();
        }
        #[allow(clippy::collapsible_if)]
        if service.watch.is_some() || service.listen.is_some() {
            if let Err(err) = self.add_watch(service) {
                tracing::error!(
                    id = service.id,
                    name = service.name,
                    ?err,
                    "failed to add watch"
                );
            }
        }
    }

    /// enqueue a [SchedulerEvent::FsWatchServiceRestart] for the given service
    pub fn on_fswatch_event(&self, service: &Service) {
        if self
            .scheduler
            .enqueue(SchedulerEvent::FsWatchServiceRestart {
                id: service.id,
                instant: Instant::now() + self.watch_restart_delay,
            })
        {
            self.wake();
        }
    }

    /// enqueue a [SchedulerEvent::PortWatchServiceStart] for the given service
    pub fn on_portwatch_event(&self, service: &Service) {
        if self
            .scheduler
            .enqueue(SchedulerEvent::PortWatchServiceStart {
                id: service.id,
                instant: Instant::now(),
            })
        {
            self.wake();
        }
    }

    /// Add watches for the given service ([PortWatch] and/or [FsWatch])
    ///
    /// Will remove existing watches and re-created it
    #[tracing::instrument(level = "TRACE", fields(name = service.name, id = service.id), skip(self, service))]
    pub fn add_watch(self: &Arc<Self>, service: &Service) -> Result<()> {
        if let Some(watch) = service.watch.as_ref() {
            let mut guard = self.watcher.lock().unwrap();
            let watcher = guard.get_or_insert_with(|| Watcher::new(Arc::downgrade(self)));
            tracing::debug!("adding fs-watch");
            watcher.add(&service.id, watch)?;
        }
        if let Some(watch) = service.listen.as_ref() {
            let mut guard = self.listener.lock().unwrap();
            let listener = guard.get_or_insert_with(|| PortListener::new(Arc::downgrade(self)));
            if !listener.has_watch(&service.id) {
                tracing::debug!("adding port-watch");
                listener.add(&service.id, watch)?;
            }
        }
        Ok(())
    }

    /// Remove watches related to given service
    pub fn remove_fswatch(&self, service: &ServiceId) {
        let mut guard = self.watcher.lock().unwrap();
        if let Some(watcher) = guard.as_mut() {
            watcher.remove(service);
        }
    }

    pub fn has_fswatch(&self, service: &ServiceId) -> bool {
        let mut guard = self.watcher.lock().unwrap();
        if let Some(watcher) = guard.as_mut() {
            return watcher.has_watch(service);
        }
        false
    }

    pub fn remove_portwatch(&self, service: &ServiceId) {
        let mut guard = self.listener.lock().unwrap();
        if let Some(listener) = guard.as_mut() {
            listener.remove(service);
        }
    }

    pub fn set_portwatch_enabled(&self, service: &ServiceId, value: bool) {
        let mut guard = self.listener.lock().unwrap();
        if let Some(listener) = guard.as_mut() {
            listener.set_enabled(service, value);
        }
    }

    /// Remove service
    pub fn remove(&self, service_id: &ServiceId) {
        self.services.remove(service_id);
        /* don't wake, worst case there'll be a spurious wakeup */
        self.scheduler.remove(service_id);
        self.remove_fswatch(service_id);
        self.remove_portwatch(service_id);
    }

    /// Retrieve latest stats
    pub fn stats(&self) -> Arc<Stats> {
        Arc::clone(&self._stats.lock().unwrap())
    }

    #[tracing::instrument(level = "TRACE", skip(self))]
    pub fn wake(&self) {
        let tid = self.tid.lock().unwrap();
        if let Some(tid) = tid.as_ref()
            && let Err(err) = Signal::kill_thread(*tid, SIGALRM)
        {
            tracing::trace!(?err, "failed to wake monitor");
        }
    }

    pub fn is_running(&self) -> bool {
        self.tid.lock().unwrap().is_some()
    }

    fn make_stdin(&self, service: &Service) -> Option<Stdio> {
        if service.listen.is_some() {
            let guard = self.listener.lock().unwrap();
            guard
                .as_ref()
                .and_then(|g| g.socket_dup(&service.id).map(Stdio::from))
        } else {
            None
        }
    }

    fn update_sysinfo(&self) {
        let mut guard = self.sysinfo.lock().unwrap();
        if let Some(sysinfo) = guard.as_mut() {
            sysinfo.update(self);
        }
    }
}

extern "C" fn guard_sighandler(sig: libc::c_int) {
    tracing::error!(
        sig = ?Signal(sig),
        pid = getpid(),
        tid = gettid(),
        "blocked signal caught"
    );
    panic!("blocked signal caught: {}", sig);
}

#[cfg(test)]
mod tests {
    use std::{str::FromStr, time::Instant};

    use super::*;

    use crate::{
        service::{Command, Status},
        utils::{
            kill_on_drop,
            signal::{SIGALRM, SIGCHLD, SIGCONT, SIGKILL, SIGSTOP, SIGTERM, Signal, SignalSet},
            tracing_utils::tracing_init,
            wait_for,
        },
    };
    use anyhow::{Context, Result};
    use serial_test::serial;

    #[ctor::ctor(unsafe)]
    fn prepare() {
        tracing_init(std::io::stdout, Some("debug")).expect("failed to init tests-tracing");

        // rust test framewrok uses threads, the main process may handle signals
        (SignalSet::empty() + SIGALRM + SIGCHLD + SIGTERM + SIGHUP + SIGINT)
            .block()
            .expect("failed to block signals");
        tracing::trace!("test env initialized");
    }

    #[test]
    #[serial(waitpid)]
    fn check() {
        let mon = Arc::<Monitor>::default();
        mon.insert(Service::new("test_stop", Command::new("ls", ["-la"])));
        mon.insert(Service::new("test_crash", Command::new("false", ["-la"])));
        mon.services.iter().for_each(|s| s.start(None, None));

        wait_for!({
            mon.on_sigchld();
            mon.services.iter().all(|s| s.info().pid.is_none())
        })
        .expect("all process should stop");

        for service in mon.services.iter() {
            let info = service.info();
            tracing::trace!(name = service.name, ?info);
            assert_ne!(info.end_time, None);
            assert_ne!(info.status, Status::Running);
            assert_eq!(info.pid, None);
        }
    }

    #[test]
    #[serial(waitpid)]
    fn sigchld() -> Result<()> {
        let sigset = SignalSet::default() + SIGALRM + SIGCHLD + SIGTERM;

        for sig in &sigset {
            sig.set_handler(guard_sighandler)?;
        }

        let blocked = sigset.block()?;
        let srv = Service::new("test_crash", Command::new("false", ["-la"]));

        srv.start(None, None);

        assert_eq!(sigset.wait()?, SIGCHLD);
        Monitor::default().on_sigchld();

        blocked.restore()?;
        Ok(())
    }

    #[test]
    #[serial(waitpid)]
    /// ensure that signals are unblocked for the child process
    fn sigterm_child() -> Result<()> {
        let mon = Arc::<Monitor>::default();
        let service = mon.insert(Service::new(
            "test_sigterm_child",
            Command::new("sleep", ["300"]),
        ));

        let join_handle = {
            let mon = Arc::clone(&mon);
            std::thread::spawn(move || mon.run())
        };
        let _drop_guard = kill_on_drop(join_handle);
        wait_for!(
            service.info().restarts == 1,
            "restarts:{}",
            service.info().restarts
        )
        .expect("failed to start");

        match service.info().pid {
            Some(pid) => Signal::kill(pid, SIGKILL)?,
            None => panic!("process not started"),
        };
        wait_for!(
            service.info().restarts != 1,
            "restarts:{}",
            service.info().restarts
        )
        .expect("should have restarted");

        Ok(())
    }

    #[test]
    #[serial(waitpid)]
    fn restart() -> Result<()> {
        let mon = Arc::new(Monitor {
            stats_interval: std::time::Duration::from_millis(100),
            ..Default::default()
        });
        let service = mon.insert(Service::new("test_restart", Command::new("false", ["-la"])));

        let join_handle = {
            let mon = Arc::clone(&mon);
            std::thread::spawn(move || mon.run())
        };
        let _drop_guard = kill_on_drop(join_handle);
        wait_for!(
            service.info().restarts > 1,
            "not restarted {:?}",
            service.info()
        )?;

        Ok(())
    }

    #[test]
    #[serial(waitpid)]
    fn restart_throttle() -> Result<()> {
        let mon = Arc::new(Monitor {
            restart_interval: std::time::Duration::from_millis(100),
            ..Default::default()
        });
        let service = mon.insert(Service::new("test_restart", Command::new("sleep", ["300"])));

        let join_handle = {
            let mon = Arc::clone(&mon);
            std::thread::spawn(move || mon.run())
        };
        let _drop_guard = kill_on_drop(join_handle);

        wait_for!(
            service.info().pid.is_some(),
            "not started {:?}",
            service.info()
        )?;
        Signal::kill(service.info().pid.unwrap(), SIGKILL)?;
        wait_for!(
            service.info().restarts >= 2,
            "not restarted {:?}",
            service.info()
        )?;
        assert_eq!(service.info().throttle, 1);

        wait_for!(
            service.info().pid.is_some(),
            "not started {:?}",
            service.info()
        )?;
        Signal::kill(service.info().pid.unwrap(), SIGKILL)?;
        wait_for!(
            service.info().restarts >= 3,
            "not restarted {:?}",
            service.info()
        )?;
        assert_eq!(service.info().throttle, 2);

        wait_for!(
            service.info().pid.is_some(),
            "not started {:?}",
            service.info()
        )?;
        Signal::kill(service.info().pid.unwrap(), SIGKILL)?;
        wait_for!(
            service.info().restarts >= 4,
            "not restarted {:?}",
            service.info()
        )?;
        assert_eq!(service.info().throttle, 4);

        wait_for!(
            service.info().pid.is_some(),
            "not started {:?}",
            service.info()
        )?;
        std::thread::sleep(std::time::Duration::from_millis(100) * 4 * 2);
        Signal::kill(service.info().pid.unwrap(), SIGKILL)?;
        wait_for!(
            service.info().restarts >= 5,
            "not restarted {:?}",
            service.info()
        )?;
        assert_eq!(service.info().throttle, 1);

        Ok(())
    }

    #[test]
    #[serial(waitpid)]
    fn manual_restart() -> Result<()> {
        let mon = Monitor::new();
        let service = mon.insert(Service::new("test_restart", Command::new("sleep", ["300"])));

        let join_handle = {
            let mon = Arc::clone(&mon);
            std::thread::spawn(move || mon.run())
        };
        let _drop_guard = kill_on_drop(join_handle);
        wait_for!(service.info().pid.is_some()).context("not started")?;

        mon.restart(&service);
        wait_for!(
            service.info().restarts == 2,
            "not started {:?}",
            service.info()
        )?;
        mon.stop(&service);

        Ok(())
    }

    #[test]
    #[serial(waitpid)]
    fn stopped() -> Result<()> {
        let mon = Arc::new(Monitor {
            stats_interval: std::time::Duration::from_millis(250),
            ..Default::default()
        });
        let service = mon.insert(Service::new("test_stopped", Command::new("sleep", ["300"])));

        let join_handle = {
            let mon = Arc::clone(&mon);
            std::thread::spawn(move || mon.run())
        };
        let _drop_guard = kill_on_drop(join_handle);

        wait_for!(service.info().pid.is_some()).context("not started")?;
        let info = service.info();
        assert_ne!(None, info.pid);

        Signal::kill(info.pid.unwrap(), SIGSTOP)?;
        wait_for!(
            service.info().status == Status::Stopped,
            "not stopped {:?}",
            service.info()
        )?;

        Signal::kill(info.pid.unwrap(), SIGCONT)?;

        wait_for!(
            service.info().status == Status::Running,
            Duration::from_secs(10), // there's a 5 secs delay in sysinfo on Mac
            "not running {:?}",
            service.info()
        )?;

        Ok(())
    }

    #[test]
    #[serial(waitpid)]
    fn scheduled() -> Result<()> {
        use croner::Cron;
        let mon = Monitor::new();
        let mut service = Service::new("test_stopped", Command::new("sleep", ["300"]));
        service.schedule = Some(Box::new(Cron::from_str("* * * * * *")?));
        let service = mon.insert(service);
        let now = Instant::now();

        let join_handle = {
            let mon = Arc::clone(&mon);
            std::thread::spawn(move || mon.run())
        };
        let _drop_guard = kill_on_drop(join_handle);

        wait_for!(
            service.info().restarts >= 3,
            "not scheduled {}",
            service.info().restarts
        )?;
        assert!(now.elapsed() >= Duration::from_secs(2));

        mon.stop(&service);
        wait_for!(
            service.info().pid.is_none(),
            "not stopped {:?}",
            service.info()
        )?;
        Ok(())
    }
}
