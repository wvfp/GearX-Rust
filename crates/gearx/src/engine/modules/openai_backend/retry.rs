//! Exponential-backoff retry for HTTP LLM calls.

use std::future::Future;
use std::time::Duration;

use crate::engine::kernel::agent_core::error::LlmError;

/// Run `op` up to `max_attempts` times, doubling the delay after each
/// retryable failure. Stops early on success or non-retryable error.
pub async fn with_retry<T, F, Fut>(
    max_attempts: u32,
    initial_backoff: Duration,
    mut op: F,
) -> Result<T, LlmError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, LlmError>>,
{
    let mut backoff = initial_backoff;
    for attempt in 1..=max_attempts {
        match op().await {
            Ok(v) => return Ok(v),
            Err(e) => {
                if !is_retryable(&e) || attempt == max_attempts {
                    return Err(e);
                }
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(Duration::from_secs(30));
            }
        }
    }
    unreachable!("loop exits with Ok or Err")
}

fn is_retryable(e: &LlmError) -> bool {
    matches!(
        e,
        LlmError::RateLimited { .. } | LlmError::Server(_) | LlmError::Network(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[tokio::test]
    async fn retries_on_rate_limited_then_succeeds() {
        let calls = AtomicU32::new(0);
        let result: Result<&'static str, LlmError> =
            with_retry(3, Duration::from_millis(1), || async {
                let n = calls.fetch_add(1, Ordering::SeqCst);
                if n < 1 {
                    Err(LlmError::RateLimited {
                        retry_after: Duration::from_millis(1),
                    })
                } else {
                    Ok("ok")
                }
            })
            .await;
        assert_eq!(result.unwrap(), "ok");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn does_not_retry_on_auth() {
        let calls = AtomicU32::new(0);
        let result: Result<&'static str, LlmError> =
            with_retry(3, Duration::from_millis(1), || async {
                calls.fetch_add(1, Ordering::SeqCst);
                Err(LlmError::Auth("nope".into()))
            })
            .await;
        assert!(matches!(result, Err(LlmError::Auth(_))));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn gives_up_after_max_attempts() {
        let calls = AtomicU32::new(0);
        let result: Result<&'static str, LlmError> =
            with_retry(3, Duration::from_millis(1), || async {
                calls.fetch_add(1, Ordering::SeqCst);
                Err(LlmError::Server("boom".into()))
            })
            .await;
        assert!(matches!(result, Err(LlmError::Server(_))));
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }
}
