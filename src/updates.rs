use std::time::Duration;

use gpui::{Context, Task};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_URL: &str = "https://github.com/cod7ce/BatchDiff/releases";
pub const FEED_URL: &str =
    "https://github.com/cod7ce/BatchDiff/releases/latest/download/appcast.xml";

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateState {
    Ready,
    Checking,
    Available,
    Current,
    Error,
    Disabled,
    Unavailable,
    InstallPending,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct UpdateStatus {
    pub state: UpdateState,
    pub message: String,
    pub version: Option<String>,
    pub can_check: bool,
}

impl Default for UpdateStatus {
    fn default() -> Self {
        Self {
            state: UpdateState::Unavailable,
            message: "The updater is unavailable.".into(),
            version: None,
            can_check: false,
        }
    }
}

impl UpdateStatus {
    fn should_poll(&self) -> bool {
        !matches!(self.state, UpdateState::Disabled | UpdateState::Unavailable)
    }
}

pub struct Updater {
    pub status: UpdateStatus,
    _poll_task: Option<Task<()>>,
}

impl Updater {
    pub fn new(enabled: bool, cx: &mut Context<Self>) -> Self {
        initialize_updater(enabled);
        let status = updater_status();
        let poll_task = status.should_poll().then(|| {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(500))
                        .await;
                    match this.update(cx, |this, cx| {
                        this.refresh(cx);
                        this.status.should_poll()
                    }) {
                        Ok(true) => {}
                        Ok(false) | Err(_) => break,
                    }
                }
            })
        });
        Self {
            status,
            _poll_task: poll_task,
        }
    }

    pub fn check(&mut self, cx: &mut Context<Self>) {
        if self.status.can_check {
            check_for_updates();
            self.refresh(cx);
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let mut status = updater_status();
        if status.state == UpdateState::InstallPending {
            resume_update_install(true);
            status = updater_status();
        }
        if status != self.status {
            self.status = status;
            cx.notify();
        }
    }
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn bd_updater_initialize(enabled: bool);
    fn bd_updater_check();
    fn bd_updater_status() -> *mut std::ffi::c_char;
    fn bd_updater_resume_install(allowed: bool);
    fn bd_updater_set_termination_handler(handler: extern "C" fn() -> bool);
}

pub fn initialize_updater(enabled: bool) {
    let enabled = enabled && std::env::var_os("BATCHDIFF_CONFIG_DIR").is_none();
    #[cfg(target_os = "macos")]
    unsafe {
        bd_updater_initialize(enabled);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = enabled;
}

pub fn check_for_updates() {
    #[cfg(target_os = "macos")]
    unsafe {
        bd_updater_check();
    }
}

pub fn resume_update_install(allowed: bool) {
    #[cfg(target_os = "macos")]
    unsafe {
        bd_updater_resume_install(allowed);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = allowed;
}

type TerminationHandler = Box<dyn FnMut() -> bool>;

thread_local! {
    static UPDATE_TERMINATION_HANDLER: std::cell::RefCell<Option<TerminationHandler>> =
        std::cell::RefCell::new(None);
}

extern "C" fn prepare_update_termination() -> bool {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        UPDATE_TERMINATION_HANDLER.with(|slot| {
            let Ok(mut handler) = slot.try_borrow_mut() else {
                return false;
            };
            handler.as_mut().is_some_and(|handler| handler())
        })
    }))
    .unwrap_or(false)
}

pub fn set_update_termination_handler(handler: impl FnMut() -> bool + 'static) {
    UPDATE_TERMINATION_HANDLER.with(|slot| *slot.borrow_mut() = Some(Box::new(handler)));
    #[cfg(target_os = "macos")]
    unsafe {
        bd_updater_set_termination_handler(prepare_update_termination);
    }
}

pub fn updater_status() -> UpdateStatus {
    #[cfg(target_os = "macos")]
    {
        let pointer = unsafe { bd_updater_status() };
        if !pointer.is_null() {
            let result =
                serde_json::from_slice(unsafe { std::ffi::CStr::from_ptr(pointer).to_bytes() });
            unsafe { libc::free(pointer.cast()) };
            return result.unwrap_or_else(|error| UpdateStatus {
                state: UpdateState::Error,
                message: format!("Could not read update status: {error}"),
                version: None,
                can_check: false,
            });
        }
    }
    UpdateStatus::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn termination_handler_fails_closed_without_unwinding() {
        UPDATE_TERMINATION_HANDLER.with(|slot| *slot.borrow_mut() = None);
        assert!(!prepare_update_termination());
        UPDATE_TERMINATION_HANDLER.with(|slot| *slot.borrow_mut() = Some(Box::new(|| true)));
        assert!(prepare_update_termination());
        UPDATE_TERMINATION_HANDLER.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|| panic!("simulated panic")));
        });
        assert!(!prepare_update_termination());
        UPDATE_TERMINATION_HANDLER.with(|slot| *slot.borrow_mut() = None);
    }

    #[test]
    fn parses_native_status_json() {
        let status: UpdateStatus = serde_json::from_str(
            r#"{"state":"available","message":"Version 0.2.0 is available.","version":"0.2.0","can_check":true}"#,
        )
        .unwrap();
        assert_eq!(status.state, UpdateState::Available);
        assert_eq!(status.version.as_deref(), Some("0.2.0"));
        assert!(status.should_poll());
    }
}
