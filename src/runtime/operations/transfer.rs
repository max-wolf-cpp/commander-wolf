use std::time::{Duration, Instant};

use crate::file_operations::progress::OperationProgress;

const SAMPLE: Duration = Duration::from_millis(250);
const STALLED: Duration = Duration::from_secs(2);

/// Sample coalesced worker updates so the number of callbacks does not affect smoothing.
#[derive(Default)]
pub(super) struct TransferMeter {
    baseline: Option<(Instant, u64)>,
    speed: Option<u64>,
    last: Option<OperationProgress>,
}

impl TransferMeter {
    pub(super) fn poll(
        &mut self,
        incoming: Option<OperationProgress>,
        now: Instant,
    ) -> Option<OperationProgress> {
        let Some(mut progress) = incoming else {
            let (start, _) = self.baseline?;
            if now.duration_since(start) < STALLED {
                return None;
            }
            let mut stalled = self.last.take()?;
            stalled.transfer.as_mut()?.bytes_per_second = Some(0);
            self.baseline = None;
            self.speed = None;
            return Some(stalled);
        };

        if let Some(transfer) = &mut progress.transfer {
            let bytes = transfer.bytes;
            let (start, previous) = *self.baseline.get_or_insert((now, bytes));
            let elapsed = now.duration_since(start);
            if elapsed >= SAMPLE && (bytes > previous || elapsed >= STALLED) {
                let seconds = elapsed.as_secs_f64();
                let rate = bytes.saturating_sub(previous) as f64 / seconds;
                // Exponential moving average with a one-second time constant.
                let smoothed = match self.speed {
                    Some(old) if old > 0 && rate > 0.0 => {
                        rate + (old as f64 - rate) * (-seconds).exp()
                    }
                    _ => rate,
                };
                self.speed = Some(smoothed.round() as u64);
                self.baseline = Some((now, bytes));
            }
            transfer.bytes_per_second = self.speed;
            self.last = Some(progress.clone());
        } else {
            *self = Self::default();
        }
        Some(progress)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_operations::{FileOperationKind, progress::TransferProgress};

    #[test]
    fn speed_uses_timed_samples_smooths_bursts_and_expires_when_idle() {
        let start = Instant::now();
        let mut meter = TransferMeter::default();
        let update = |bytes| {
            let mut progress = OperationProgress::new(FileOperationKind::Copy);
            progress.transfer = Some(TransferProgress {
                bytes,
                total: Some(10_000),
                bytes_per_second: None,
            });
            Some(progress)
        };
        let speed = |progress: Option<OperationProgress>| {
            progress.unwrap().transfer.unwrap().bytes_per_second
        };
        assert_eq!(speed(meter.poll(update(0), start)), None);
        assert_eq!(speed(meter.poll(update(50), start + SAMPLE / 2)), None);
        assert_eq!(speed(meter.poll(update(250), start + SAMPLE)), Some(1000));
        let rate = speed(meter.poll(update(1000), start + SAMPLE * 2)).unwrap();
        assert!((1001..3000).contains(&rate));
        assert!(meter.poll(None, start + SAMPLE * 3).is_none());
        assert_eq!(
            speed(meter.poll(None, start + SAMPLE * 2 + STALLED)),
            Some(0)
        );
        assert!(meter.poll(None, start + STALLED * 2).is_none());
        assert_eq!(speed(meter.poll(update(1400), start + STALLED * 3)), None);
    }
}
