//! Keeps subsystem status indicators current by following the container
//! engine's event stream instead of polling it.

use std::cell::RefCell;

use apx_core::events::{parse_event_line, ContainerState};
use apx_core::dbox::Invocation;
use gtk::prelude::*;
use gtk::{gio, glib};

use crate::window::ApxWindow;

const RETRY_SECONDS: u32 = 10;

thread_local! {
    static RUNNING: RefCell<Option<gio::Subprocess>> = const { RefCell::new(None) };
}

/// Starts following events; the stream is restarted if the engine goes away.
pub fn watch(window: &ApxWindow) {
    let weak = window.downgrade();
    glib::spawn_future_local(async move {
        loop {
            let Some(window) = weak.upgrade() else { return };
            let Ok(dbox) = window.apx().dbox().map(|dbox| dbox.events_invocation()) else { return };
            drop(window);

            if let Err(error) = follow(&weak, &dbox).await {
                eprintln!("apx-gui: event stream stopped: {error}");
            }
            glib::timeout_future_seconds(RETRY_SECONDS).await;
        }
    });
}

/// Stops the event process; called when the application shuts down.
pub fn stop() {
    RUNNING.with(|running| {
        if let Some(process) = running.borrow_mut().take() {
            process.force_exit();
        }
    });
}

async fn follow(weak: &glib::WeakRef<ApxWindow>, invocation: &Invocation) -> Result<(), glib::Error> {
    let launcher = gio::SubprocessLauncher::new(gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE);
    for (key, value) in &invocation.env {
        launcher.setenv(key, value, true);
    }
    let program = invocation.program.as_os_str();
    let arguments: Vec<&std::ffi::OsStr> =
        std::iter::once(program).chain(invocation.args.iter().map(std::ffi::OsStr::new)).collect();

    let process = launcher.spawn(&arguments)?;
    let stdout = process.stdout_pipe().ok_or_else(|| glib::Error::new(gio::IOErrorEnum::Failed, "no stdout"))?;
    RUNNING.with(|running| running.replace(Some(process)));

    let reader = gio::DataInputStream::new(&stdout);
    while let Some(line) = reader.read_line_future(glib::Priority::DEFAULT).await?.map(|bytes| bytes.to_vec()) {
        let Some(window) = weak.upgrade() else { return Ok(()) };
        if let Some(event) = parse_event_line(&String::from_utf8_lossy(&line)) {
            window.set_container_state(&event.container, event.state == ContainerState::Started);
        }
    }
    Ok(())
}
