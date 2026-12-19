use anyhow::{Result, anyhow};
use serde_yaml_ng::{Mapping, Value};

pub fn prepend(config: &mut Mapping, rules: Vec<String>) -> Result<()> {
    if rules.is_empty() {
        return Ok(());
    }
    let existing = config
        .entry(Value::from("rules"))
        .or_insert_with(|| Value::Sequence(Vec::new()));
    let list = existing
        .as_sequence_mut()
        .ok_or_else(|| anyhow!("Profile rules must be a sequence"))?;
    list.splice(0..0, rules.into_iter().map(Value::String));
    if config
        .get("find-process-mode")
        .and_then(Value::as_str)
        .is_some_and(|s| s.eq_ignore_ascii_case("off"))
    {
        config.insert("find-process-mode".into(), "strict".into());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prepend_to_rendered_rules_without_mutating_source_or_disabling_process_matching() -> anyhow::Result<()> {
        let original: Mapping = serde_yaml_ng::from_str("find-process-mode: off\nrules:\n  - MATCH,Proxy")?;
        let mut rendered = original.clone();
        let rule = r"PROCESS-PATH,C:\Space War\game.exe,DIRECT".to_owned();
        prepend(&mut rendered, vec![rule.clone()])?;
        assert_eq!(rendered["rules"][0].as_str(), Some(rule.as_str()));
        assert_eq!(rendered["rules"][1].as_str(), Some("MATCH,Proxy"));
        assert_eq!(rendered["find-process-mode"].as_str(), Some("strict"));
        let mut untouched = original.clone();
        prepend(&mut untouched, vec![])?;
        assert_eq!(untouched, original);
        Ok(())
    }
}
