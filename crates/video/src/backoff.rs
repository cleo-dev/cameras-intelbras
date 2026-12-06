use std::time::Duration;

/// Intervalo antes da tentativa `attempt` (1, 2, 3…): 1 s, 2 s, 4 s… até 30 s.
pub fn delay(attempt: u32) -> Duration {
    let secs = 1u64
        .checked_shl(attempt.saturating_sub(1))
        .unwrap_or(u64::MAX)
        .min(30);
    Duration::from_secs(secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence() {
        let s: Vec<u64> = (1..=8).map(|a| delay(a).as_secs()).collect();
        assert_eq!(s, vec![1, 2, 4, 8, 16, 30, 30, 30]);
        assert_eq!(delay(0).as_secs(), 1);
        assert_eq!(delay(200).as_secs(), 30);
    }
}
