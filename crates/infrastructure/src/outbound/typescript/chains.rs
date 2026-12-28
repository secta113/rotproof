//! A chain of names a file writes, `a.b["c"]`, read through what is gone when the code runs: the parentheses and
//! TypeScript's casts (`as`, `satisfies`, `!`, `<T>`) around it or around a part of it. Whoever asks what a callee
//! names asks here, so that the readers do not differ on what a call calls.

use oxc_ast::ast::{
    ChainElement, ComputedMemberExpression, Expression, IdentifierReference, JSXMemberExpression,
    JSXMemberExpressionObject, StaticMemberExpression,
};
use oxc_semantic::{ReferenceId, Scoping};

use super::literal;

/// The names of the global object: what it holds is a global, so `window.fetch` is `fetch`.
const GLOBAL_OBJECTS: [&str; 4] = ["globalThis", "window", "self", "global"];

/// Where a chain starts.
#[derive(Clone)]
pub(super) enum Root {
    /// A name, and the reference semantic analysis resolved it with
    Name {
        name: String,
        reference: Option<ReferenceId>,
    },
    /// `import.meta`
    ImportMeta,
}

/// A chain of static names: where it starts, the properties after it, and the offset it starts at.
#[derive(Clone)]
pub(super) struct Chain {
    pub(super) root: Root,
    pub(super) keys: Vec<String>,
    pub(super) at: u32,
}

impl Chain {
    /// This chain with one more property after it.
    pub(super) fn with(&self, key: String) -> Chain {
        let mut chain = self.clone();
        chain.keys.push(key);
        chain
    }

    /// The names of the global this chain is, without the global object in front, whichever name that has; `None` when
    /// the file binds its first name, and for `import.meta`.
    pub(super) fn global(&self, scoping: &Scoping) -> Option<Vec<String>> {
        let Root::Name { name, reference } = &self.root else {
            return None;
        };
        if scoping.get_reference((*reference)?).symbol_id().is_some() {
            return None;
        }
        let mut parts = vec![name.clone()];
        parts.extend(self.keys.iter().cloned());
        while parts.len() >= 2 && GLOBAL_OBJECTS.contains(&parts[0].as_str()) {
            parts.remove(0);
        }
        Some(parts)
    }
}

/// Whether `callee` is the global `require`: the name, bound by nothing in the file, or a property of the global
/// object.
pub(super) fn is_require(scoping: &Scoping, callee: &Expression) -> bool {
    chain_of(callee)
        .and_then(|chain| chain.global(scoping))
        .is_some_and(|parts| parts == ["require"])
}

/// Whether `callee` is `import.meta.resolve`, which names a module as `import()` does, from the file it is written in.
pub(super) fn is_resolve(callee: &Expression) -> bool {
    chain_of(callee)
        .is_some_and(|chain| matches!(chain.root, Root::ImportMeta) && chain.keys == ["resolve"])
}

/// The chain `expression` is, if it is one.
pub(super) fn chain_of(expression: &Expression) -> Option<Chain> {
    match expression {
        Expression::Identifier(id) => Some(name_of(id)),
        Expression::ImportMeta(meta) => Some(Chain {
            root: Root::ImportMeta,
            keys: Vec::new(),
            at: meta.span.start,
        }),
        Expression::ParenthesizedExpression(inner) => chain_of(&inner.expression),
        Expression::TSAsExpression(inner) => chain_of(&inner.expression),
        Expression::TSSatisfiesExpression(inner) => chain_of(&inner.expression),
        Expression::TSTypeAssertion(inner) => chain_of(&inner.expression),
        Expression::TSNonNullExpression(inner) => chain_of(&inner.expression),
        Expression::TSInstantiationExpression(inner) => chain_of(&inner.expression),
        Expression::ChainExpression(chain) => match &chain.expression {
            ChainElement::TSNonNullExpression(inner) => chain_of(&inner.expression),
            ChainElement::StaticMemberExpression(member) => static_chain(member),
            ChainElement::ComputedMemberExpression(member) => computed_chain(member),
            _ => None,
        },
        Expression::StaticMemberExpression(member) => static_chain(member),
        Expression::ComputedMemberExpression(member) => computed_chain(member),
        _ => None,
    }
}

pub(super) fn name_of(id: &IdentifierReference) -> Chain {
    Chain {
        root: Root::Name {
            name: id.name.to_string(),
            reference: id.reference_id.get(),
        },
        keys: Vec::new(),
        at: id.span.start,
    }
}

pub(super) fn static_chain(member: &StaticMemberExpression) -> Option<Chain> {
    Some(chain_of(&member.object)?.with(member.property.name.to_string()))
}

pub(super) fn computed_chain(member: &ComputedMemberExpression) -> Option<Chain> {
    let key = literal(&member.expression)?;
    Some(chain_of(&member.object)?.with(key.to_string()))
}

/// The chain `<A.B.C />` names: `None` when it starts at `this`.
pub(super) fn jsx_chain(member: &JSXMemberExpression) -> Option<Chain> {
    let object = match &member.object {
        JSXMemberExpressionObject::IdentifierReference(id) => name_of(id),
        JSXMemberExpressionObject::MemberExpression(inner) => jsx_chain(inner)?,
        JSXMemberExpressionObject::ThisExpression(_) => return None,
    };
    Some(object.with(member.property.name.to_string()))
}
