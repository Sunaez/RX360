//! Writes files out of sight, one after the other in the order they were asked for. Waiting for a disk
//! must not cost a frame, and a save is only done when it is on the disk itself.
use std::{collections::VecDeque, sync::mpsc, time::Duration};

type Work = Box<dyn FnOnce() -> Result<(), String> + Send>;

enum Job {
    /// What to say if it fails, what it writes all of, if it does, and the work.
    Do(&'static str, Option<String>, Work),
    /// Say when everything before this is done.
    Tell(mpsc::Sender<()>),
}

#[derive(Clone)]
pub struct Saver(mpsc::Sender<Job>);

impl Saver {
    /// `failed` is told what was not saved, and why.
    pub fn start(failed: impl Fn(&'static str, String) + Send + 'static) -> Self {
        let (tx, jobs) = mpsc::channel::<Job>();
        std::thread::spawn(move || {
            while let Ok(first) = jobs.recv() {
                let mut all: VecDeque<Job> = std::iter::once(first).chain(jobs.try_iter()).collect();
                while let Some(job) = all.pop_front() {
                    match job {
                        // The same will be written again in a moment, as when a slider is moved.
                        Job::Do(_, Some(what), _) if all.iter().any(|j| matches!(j, Job::Do(_, Some(w), _) if *w == what)) => {}
                        Job::Do(words, _, work) => {
                            if let Err(e) = work() {
                                failed(words, e);
                            }
                        }
                        Job::Tell(to) => _ = to.send(()),
                    }
                }
            }
        });
        Self(tx)
    }

    /// Replace a whole file. If that waits when the same one, by this name, is to be replaced again,
    /// only the last is written.
    pub fn replace(&self, words: &'static str, name: impl Into<String>, work: impl FnOnce() -> Result<(), String> + Send + 'static) {
        let _ = self.0.send(Job::Do(words, Some(name.into()), Box::new(work)));
    }

    /// Change a file, or do something else that has to wait for its turn.
    pub fn change(&self, words: &'static str, work: impl FnOnce() -> Result<(), String> + Send + 'static) {
        let _ = self.0.send(Job::Do(words, None, Box::new(work)));
    }

    /// Wait until everything is written: before it is read again, and before the program ends. A disk
    /// that does not answer is not waited for without end.
    pub fn finish(&self) {
        let (tx, done) = mpsc::channel();
        if self.0.send(Job::Tell(tx)).is_ok() && done.recv_timeout(Duration::from_secs(5)) == Err(mpsc::RecvTimeoutError::Timeout) {
            crate::note!(Warn, "dashboard", "saving takes too long to wait for");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn everything_is_saved_in_order_and_failures_are_told() {
        let (did, failed) = (Arc::new(Mutex::new(vec![])), Arc::new(Mutex::new(vec![])));
        let to = failed.clone();
        let s = Saver::start(move |w, e| to.lock().unwrap().push(format!("{w}: {e}")));
        let one = |n: &'static str| {
            let did = did.clone();
            move || {
                did.lock().unwrap().push(n);
                Ok(())
            }
        };
        // Holds the others up until all of them are waiting.
        let (go, wait) = mpsc::channel::<()>();
        s.change("first", move || wait.recv().map_err(|e| e.to_string()));
        s.replace("settings", "settings", one("old settings"));
        s.replace("book", "book", one("book"));
        s.change("list", one("list"));
        s.replace("settings", "settings", one("new settings"));
        s.change("other", || Err("the disk is full".into()));
        s.change("last", one("last"));
        go.send(()).unwrap();
        s.finish();
        let all = did.lock().unwrap().clone();
        // The thread may have taken the first one before the others were there, and then it looks at them together.
        assert_eq!(all, ["book", "list", "new settings", "last"]);
        assert_eq!(*failed.lock().unwrap(), ["other: the disk is full"]);
    }
}
