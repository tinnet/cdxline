use git2::{Repository, StatusOptions};
use serde_json::{Value, json};
use std::path::Path;
// Monokai Pro palette at ~60% brightness
const GREEN: &str = "#7a9e56";
const CYAN: &str = "#5a9ea0";
const PURPLE: &str = "#7a6db0";
const YELLOW: &str = "#b09a42";
const LIGHT_GRAY: &str = "white";
const GRAY: &str = "status-metadata";
const RED: &str = "#b0435e";
const ORANGE: &str = "#ae6947";

// Repo mark: shape x color = 72 combinations. Single-codepoint, one column wide,
// and without an emoji presentation, so terminals agree on their width.
const MARK_SHAPES: [&str; 12] = ["●", "■", "▲", "▼", "◆", "★", "✚", "✦", "✿", "◐", "✱", "⬢"];
const MARK_COLORS: [&str; 6] = [RED, ORANGE, YELLOW, GREEN, CYAN, PURPLE];

/// Deterministic shape + color for a repo name (32-bit FNV-1a over its UTF-8 bytes).
fn repo_mark(name: &str) -> Value {
    let hash = name.bytes().fold(0x811c9dc5u32, |h, b| {
        (h ^ b as u32).wrapping_mul(0x01000193)
    }) as usize;
    let shape = MARK_SHAPES[hash % MARK_SHAPES.len()];
    let color = MARK_COLORS[hash / MARK_SHAPES.len() % MARK_COLORS.len()];
    span(color, shape)
}

/// Green below 50%, yellow below 80%, red from 80%.
fn usage_color(pct: f64) -> &'static str {
    if pct >= 80.0 {
        RED
    } else if pct >= 50.0 {
        YELLOW
    } else {
        GREEN
    }
}

/// Compact time left: `2d3h`, `1h20m`, `45m`, `<1m`.
fn human_duration(secs: u64) -> String {
    let (days, hours, mins) = (secs / 86400, secs % 86400 / 3600, secs % 3600 / 60);
    if days > 0 {
        format!("{days}d{hours}h")
    } else if hours > 0 {
        format!("{hours}h{mins}m")
    } else if mins > 0 {
        format!("{mins}m")
    } else {
        "<1m".to_string()
    }
}

fn human_tokens(n: u64) -> String {
    if n >= 1_000_000 {
        let m = format!("{:.1}", n as f64 / 1_000_000.0);
        format!("{}M", m.strip_suffix(".0").unwrap_or(&m))
    } else if n >= 10_000 {
        format!("{}k", n / 1000)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1000.0)
    } else {
        format!("{}", n)
    }
}

fn short_path(path: &str) -> String {
    let path = Path::new(path);
    let Some(name) = path.file_name() else {
        return path.display().to_string();
    };
    match path.parent().and_then(Path::file_name) {
        Some(parent) => format!("{}/{}", parent.to_string_lossy(), name.to_string_lossy()),
        None => name.to_string_lossy().into_owned(),
    }
}

fn span(color: &str, text: impl AsRef<str>) -> Value {
    let text: String = text
        .as_ref()
        .chars()
        .filter(|c| !c.is_control())
        .take(512)
        .collect();
    json!({"type":"text","props":{"color":color},"children":[text]})
}

#[derive(Default)]
pub struct Footer {
    repo: Option<Repository>,
}

impl Footer {
    fn git(&mut self, cwd: &str) -> Option<(Value, Value)> {
        // Discover on every read so nested repos and worktree switches are visible.
        let dir = Repository::discover_path(cwd, std::iter::empty::<&Path>()).ok()?;
        if self.repo.as_ref().map(Repository::path) != Some(dir.as_path()) {
            self.repo = Repository::open(dir).ok();
        }
        let repo = self.repo.as_ref()?;
        let mark = repo_mark(&repo.workdir()?.file_name()?.to_string_lossy());
        let head = repo.head().or_else(|_| repo.find_reference("HEAD")).ok()?;
        let branch = head
            .symbolic_target()
            .and_then(|s| s.strip_prefix("refs/heads/"))
            .or_else(|| head.shorthand())?;
        let dirty = repo
            .statuses(Some(
                StatusOptions::new()
                    .include_untracked(true)
                    .exclude_submodules(true),
            ))
            .is_ok_and(|s| !s.is_empty());
        Some((
            mark,
            span(PURPLE, format!("{branch}{}", if dirty { "*" } else { "" })),
        ))
    }

    pub fn render(&mut self, state: &Value, now: u64) -> Value {
        let thread = &state["thread"];
        let model = &thread["model"];
        let mut name = vec![span(
            GREEN,
            model["display_name"].as_str().unwrap_or("Codex"),
        )];
        if let Some(level) = model["reasoning_level"].as_str() {
            name.extend([span(GRAY, " ("), span(YELLOW, level), span(GRAY, ")")]);
        }
        let mut fields = vec![name];
        if let Some(cwd) = thread["workspace"]["cwd"]
            .as_str()
            .filter(|p| !p.is_empty())
        {
            let path = span(CYAN, short_path(cwd));
            if let Some((mark, branch)) = self.git(cwd) {
                fields.push(vec![mark, json!(" "), path]);
                fields.push(vec![branch]);
            } else {
                fields.push(vec![path]);
            }
        }
        let usage = &thread["usage"];
        let ctx = &usage["context"];
        if let (Some(pct), Some(size)) = (
            ctx["used_percentage"].as_f64(),
            ctx["context_window_size"].as_u64(),
        ) {
            fields.push(vec![span(
                YELLOW,
                format!("{pct:.0}%/{} ctx", human_tokens(size)),
            )]);
        }
        if let Some(limits) = state["account"]["rate_limits"].as_array() {
            let quota =
                limits
                    .iter()
                    .find(|q| q["limit_id"] == "codex")
                    .or(match limits.as_slice() {
                        [only] => Some(only),
                        _ => None,
                    });
            if let Some(q) = quota {
                let mut rates = vec![];
                for (minutes, label) in [(300, "/5h"), (10080, "/7d")] {
                    let Some(w) = [&q["primary_limit"], &q["secondary_limit"]]
                        .into_iter()
                        .find(|w| w["window_minutes"] == minutes)
                    else {
                        continue;
                    };
                    let Some(pct) = w["used_percent"].as_f64() else {
                        continue;
                    };
                    if !rates.is_empty() {
                        rates.push(json!(" "));
                    }
                    rates.extend([
                        span(usage_color(pct), format!("{pct:.0}%")),
                        span(GRAY, label),
                    ]);
                    if pct >= 80.
                        && let Some(at) = w["resets_at"].as_u64().filter(|&at| at > now)
                    {
                        rates.push(span(GRAY, format!(" ↻{}", human_duration(at - now))));
                    }
                }
                if !rates.is_empty() {
                    fields.push(rates);
                }
            }
        }
        if let Some(cost) = usage["cost"]["total_cost_usd"].as_f64() {
            fields.push(vec![
                span(GRAY, "~"),
                span(LIGHT_GRAY, format!("${cost:.2}")),
            ]);
        }
        let children: Vec<_> = fields
            .into_iter()
            .enumerate()
            .map(|(i, mut field)| {
                if i > 0 {
                    field.insert(0, span(GRAY, "| "));
                }
                json!({"type":"text","props":{"preserveWhitespace":true},"children":field})
            })
            .collect();
        json!({"type":"row","props":{"wrap":"wrap","gap":1,"rowGap":0},"children":children})
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_usage_color_thresholds() {
        assert_eq!(usage_color(0.0), GREEN);
        assert_eq!(usage_color(49.9), GREEN);
        assert_eq!(usage_color(50.0), YELLOW);
        assert_eq!(usage_color(79.9), YELLOW);
        assert_eq!(usage_color(80.0), RED);
        assert_eq!(usage_color(100.0), RED);
    }

    #[test]
    fn test_human_duration() {
        assert_eq!(human_duration(30), "<1m");
        assert_eq!(human_duration(45 * 60), "45m");
        assert_eq!(human_duration(3600 + 20 * 60 + 59), "1h20m");
        assert_eq!(human_duration(2 * 86400 + 3 * 3600 + 120), "2d3h");
    }

    #[test]
    fn test_human_tokens_small() {
        assert_eq!(human_tokens(847), "847");
    }

    #[test]
    fn test_human_tokens_low_k() {
        assert_eq!(human_tokens(1234), "1.2k");
    }

    #[test]
    fn test_human_tokens_mid_k() {
        assert_eq!(human_tokens(42000), "42k");
    }

    #[test]
    fn test_human_tokens_millions() {
        assert_eq!(human_tokens(1_523_400), "1.5M");
    }

    #[test]
    fn test_human_tokens_whole_millions() {
        assert_eq!(human_tokens(1_000_000), "1M");
    }

    #[test]
    fn test_human_tokens_zero() {
        assert_eq!(human_tokens(0), "0");
    }

    #[test]
    fn test_short_path_two_components() {
        assert_eq!(
            short_path("/Users/example/src/github.com/tinnet/ccline"),
            "tinnet/ccline"
        );
    }

    #[test]
    fn test_short_path_one_component() {
        assert_eq!(short_path("/tmp"), "tmp");
    }

    #[test]
    fn test_short_path_root() {
        assert_eq!(short_path("/"), "/");
    }

    // Pinned values: keep marks identical to ccline.
    #[test]
    fn test_repo_mark_pinned() {
        assert_eq!(repo_mark("ccline"), span(YELLOW, "◐"));
        assert_eq!(repo_mark("dotfiles"), span(ORANGE, "▼"));
        assert_eq!(repo_mark("naïve"), span(ORANGE, "✦"));
    }

    #[test]
    fn test_repo_mark_anagrams_differ() {
        assert_ne!(repo_mark("api"), repo_mark("pia"));
    }
}

#[test]
fn reset_time_and_usage_colors() {
    let state = json!({"account":{"rate_limits":[{"limit_id":"codex","primary_limit":{"window_minutes":300,"used_percent":80,"resets_at":4900}}]}});
    let mut footer = Footer::default();
    let tree = footer.render(&state, 100);
    let spans = &tree["children"][1]["children"];
    assert_eq!(spans[1], span(RED, "80%"));
    assert_eq!(spans[3], span(GRAY, " ↻1h20m"));
    assert!(!footer.render(&state, 4900).to_string().contains('↻'));
}
