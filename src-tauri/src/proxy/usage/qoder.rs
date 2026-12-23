//! Qoder SDK 官方回报；Credits 独立于美元成本，缺值不填零。
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QoderUsage {
    pub source: String,
    pub token_status: String,
    pub credits: Option<f64>,
    pub billable: Option<bool>,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cache_read_input_tokens: Option<u64>,
    pub cache_creation_input_tokens: Option<u64>,
}

impl QoderUsage {
    pub fn from_response(value: &Value) -> Option<Self> {
        let report = value.get("response").unwrap_or(value).get("qoder_usage")?;
        let result: Self = serde_json::from_value(report.clone()).ok()?;
        if result.source != "qoder_sdk"
            || !["PRESENT", "MISSING", "ZERO_UNVERIFIED"].contains(&result.token_status.as_str())
            || result.credits.is_some_and(|v| !v.is_finite() || v < 0.0)
            || [
                result.input_tokens,
                result.output_tokens,
                result.cache_read_input_tokens,
                result.cache_creation_input_tokens,
            ]
            .into_iter()
            .flatten()
            .any(|v| v > u32::MAX as u64)
        {
            return None;
        }
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn credits_and_missing_tokens_remain_independent() {
        let value = json!({"response":{"qoder_usage":{"source":"qoder_sdk", "token_status":"ZERO_UNVERIFIED", "credits":29.89}}});
        let report = QoderUsage::from_response(&value).unwrap();
        assert_eq!(report.credits, Some(29.89));
        assert_eq!(report.input_tokens, None);
        assert!(QoderUsage::from_response(
            &json!({"qoder_usage":{"source":"qoder_sdk","token_status":"MISSING","credits":-1}})
        )
        .is_none());
        assert!(QoderUsage::from_response(&json!({"qoder_usage":{"source":"qoder_sdk","token_status":"MISSING","prompt":"private"}})).is_none());
    }
}
