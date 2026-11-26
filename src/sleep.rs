use std::path::Path;

/// First prompt for a session woken from its hand-off notes.
pub fn wake_prompt(path: &Path, was_working: bool) -> String {
    let p = path.display();
    if was_working {
        format!("Read your hand-off notes at {p} and continue the task from where it was left.")
    } else {
        format!("Read your hand-off notes at {p} for context. Do not start any work; wait for instructions.")
    }
}
