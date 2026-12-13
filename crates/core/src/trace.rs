//! Optional bounded timing trace. Drain only after the UI event loop exits.
use std::{
    sync::{
        OnceLock,
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    time::{Duration, Instant},
};

struct Event {
    name: &'static str,
    start: Instant,
    elapsed: Duration,
}

static EVENTS: OnceLock<SyncSender<Event>> = OnceLock::new();

pub struct Trace {
    origin: Instant,
    events: Receiver<Event>,
}

pub fn start() -> Option<Trace> {
    std::env::var_os("BOB_TRACE")?;
    let (tx, events) = sync_channel(8192);
    let origin = Instant::now();
    EVENTS.set(tx).ok()?;
    Some(Trace { origin, events })
}

impl Trace {
    pub fn write(&self, mut output: impl std::io::Write) -> std::io::Result<()> {
        writeln!(output, "span,start_ns,duration_ns")?;
        for event in self.events.try_iter() {
            writeln!(
                output,
                "{},{},{}",
                event.name,
                event.start.duration_since(self.origin).as_nanos(),
                event.elapsed.as_nanos()
            )?;
        }
        Ok(())
    }
}

#[must_use]
pub struct Span(&'static str, Instant);

pub fn span(name: &'static str) -> Option<Span> {
    EVENTS.get().map(|_| Span(name, Instant::now()))
}

impl Drop for Span {
    fn drop(&mut self) {
        if let Some(tx) = EVENTS.get() {
            let _ = tx.try_send(Event {
                name: self.0,
                start: self.1,
                elapsed: self.1.elapsed(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trace_contains_only_completed_spans() {
        let (tx, events) = sync_channel(1);
        let trace = Trace {
            origin: Instant::now(),
            events,
        };
        assert!(EVENTS.set(tx).is_ok());
        let outer = span("outer");
        drop(span("inner"));
        drop(span("overflow"));
        let mut data = Vec::new();
        trace.write(&mut data).unwrap();
        assert!(
            String::from_utf8(data)
                .unwrap()
                .starts_with("span,start_ns,duration_ns\ninner,")
        );
        drop(outer);
        assert_eq!(trace.events.try_recv().unwrap().name, "outer");
    }
}
