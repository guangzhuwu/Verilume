//! Who asked for a recorded write and through which entry point, kept as an audit label only.

use std::cell::RefCell;

pub const ACTOR_MAX: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Window,
    CommandLine,
    Protocol,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::Window => "window",
            Origin::CommandLine => "command line",
            Origin::Protocol => "protocol",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "window" => Some(Origin::Window),
            "command line" | "command-line" | "cli" => Some(Origin::CommandLine),
            "protocol" | "mcp" => Some(Origin::Protocol),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attribution {
    pub origin: Origin,
    pub actor: Option<String>,
}

impl Default for Attribution {
    fn default() -> Self {
        Attribution {
            origin: Origin::CommandLine,
            actor: None,
        }
    }
}

/// The durable metadata a new journal or ledger record carries. `None` means a record written by
/// an older build or by hand, which readers report as unknown rather than refuse.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mark {
    pub origin: Option<String>,
    pub actor: Option<String>,
    pub confirmed: Option<bool>,
}

thread_local! {
    static CURRENT: RefCell<Vec<Attribution>> = RefCell::new(vec![Attribution::default()]);
}

pub fn current() -> Attribution {
    CURRENT.with(|stack| {
        stack
            .borrow()
            .last()
            .cloned()
            .unwrap_or_else(Attribution::default)
    })
}

pub fn mark(confirmed: Option<bool>) -> Mark {
    let have = current();
    Mark {
        origin: Some(have.origin.as_str().to_string()),
        actor: have.actor,
        confirmed,
    }
}

/// Restores the previous attribution when dropped, so an early return or panic cannot leak a
/// command's label into the next call on the same thread.
pub struct Scope;

impl Drop for Scope {
    fn drop(&mut self) {
        CURRENT.with(|stack| {
            let mut stack = stack.borrow_mut();
            if stack.len() > 1 {
                stack.pop();
            }
        });
    }
}

fn push(attribution: Attribution) -> Scope {
    CURRENT.with(|stack| stack.borrow_mut().push(attribution));
    Scope
}

/// Enters a scope with an explicit origin and actor. Call sites choose the origin themselves rather
/// than have it inferred from context.
pub fn enter(origin: Origin, actor: Option<&str>) -> Result<Scope, String> {
    let actor = match actor {
        Some(raw) => Some(check_actor(raw)?),
        None => None,
    };
    Ok(push(Attribution { origin, actor }))
}

/// Enters a scope that keeps the current origin and replaces the actor, for a command that parsed
/// `--actor` inside an entry point whose origin was already chosen.
pub fn enter_actor(actor: Option<&str>) -> Result<Scope, String> {
    let actor = match actor {
        Some(raw) => Some(check_actor(raw)?),
        None => None,
    };
    let origin = current().origin;
    Ok(push(Attribution { origin, actor }))
}

pub fn with_origin<T>(origin: Origin, f: impl FnOnce() -> T) -> T {
    let _scope = push(Attribution {
        origin,
        actor: current().actor,
    });
    f()
}

pub fn with_attribution<T>(
    origin: Origin,
    actor: Option<&str>,
    f: impl FnOnce() -> T,
) -> Result<T, String> {
    let _scope = enter(origin, actor)?;
    Ok(f())
}

/// The actor is stored verbatim but bounded: it is an audit label, never a permission.
pub fn check_actor(raw: &str) -> Result<String, String> {
    if raw.is_empty() {
        return Err("--actor needs a non-empty label".into());
    }
    if raw.chars().count() > ACTOR_MAX {
        return Err(format!(
            "--actor is longer than {ACTOR_MAX} characters; it is an audit label, not a description"
        ));
    }
    if raw.chars().any(char::is_control) {
        return Err("--actor must be a single line of text".into());
    }
    Ok(raw.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_restore_previous_attribution() {
        let before = current();
        {
            let _scope = enter(Origin::Protocol, Some("agent-1")).unwrap();
            let now = current();
            assert_eq!(now.origin, Origin::Protocol);
            assert_eq!(now.actor.as_deref(), Some("agent-1"));
            assert_eq!(mark(Some(true)).origin.as_deref(), Some("protocol"));
        }
        assert_eq!(current(), before);
    }

    #[test]
    fn actor_is_bounded_verbatim_and_rejects_control_bytes() {
        assert_eq!(check_actor(" a b ").unwrap(), " a b ");
        assert!(check_actor("").is_err());
        assert!(check_actor("a\nb").is_err());
        assert!(check_actor(&"x".repeat(ACTOR_MAX + 1)).is_err());
    }
}
