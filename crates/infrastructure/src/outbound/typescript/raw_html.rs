//! Where a TypeScript or JavaScript file puts a string into the page as HTML by a form the syntax shows, for
//! `domain::raw_html`, which says which names count ([`written`]): the attribute of a JSX element, the key of an
//! object, the property an assignment writes and the method a call calls.
//!
//! - **A key** is one with a static name: an identifier, a string, a template without expressions, and a shorthand
//!   (`{ name }`). A computed key (`{ [name]: x }`) is built at run time.
//! - **An assignment** is any target that is a member: `a.name = x`, `a.name += x`, `a["name"] = x`, and a member in a
//!   destructuring (`[a.name] = xs`) or at the head of a `for`.
//! - **A call** is of a member, `a.name(x)`, `a?.name(x)` and `a["name"](x)`. A method taken as a value and called
//!   another way (`a.name.call(a, x)`) is not seen.
//!
//! The functions of the global `document` are read from the uses (`uses.rs`), not here: only the scopes tell the
//! global from a name of the file.

use oxc_ast::ast::{
    CallExpression, Expression, JSXAttribute, JSXAttributeName, ObjectProperty, Program,
    SimpleAssignmentTarget,
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::GetSpan;

use domain::raw_html::{Form, written};
use domain::text::line_of;

use super::literal;

/// Every such place in the file whose syntax tree is `program`: the line, and what the rule names it.
pub fn read(source: &str, program: &Program) -> Vec<(usize, String)> {
    let mut reader = Reader {
        source,
        found: Vec::new(),
    };
    reader.visit_program(program);
    reader.found.sort();
    reader.found
}

struct Reader<'s> {
    source: &'s str,
    found: Vec<(usize, String)>,
}

impl Reader<'_> {
    /// The file writes `name` as `form` at `at`.
    fn add(&mut self, form: Form, name: &str, at: u32) {
        if let Some(what) = written(form, name) {
            self.found.push((line_of(self.source, at as usize), what));
        }
    }
}

impl<'a> Visit<'a> for Reader<'_> {
    fn visit_jsx_attribute(&mut self, it: &JSXAttribute<'a>) {
        if let JSXAttributeName::Identifier(name) = &it.name {
            self.add(Form::Attribute, name.name.as_str(), name.span.start);
        }
        walk::walk_jsx_attribute(self, it);
    }

    fn visit_object_property(&mut self, it: &ObjectProperty<'a>) {
        if !it.computed
            && let Some(name) = it.key.static_name()
        {
            self.add(Form::Key, &name, it.key.span().start);
        }
        walk::walk_object_property(self, it);
    }

    fn visit_simple_assignment_target(&mut self, it: &SimpleAssignmentTarget<'a>) {
        match it {
            SimpleAssignmentTarget::StaticMemberExpression(member) => {
                self.add(
                    Form::Assigned,
                    member.property.name.as_str(),
                    member.property.span.start,
                );
            }
            SimpleAssignmentTarget::ComputedMemberExpression(member) => {
                if let Some(name) = literal(&member.expression) {
                    self.add(Form::Assigned, name, member.expression.span().start);
                }
            }
            _ => {}
        }
        walk::walk_simple_assignment_target(self, it);
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        match &it.callee {
            Expression::StaticMemberExpression(member) => {
                self.add(
                    Form::Called,
                    member.property.name.as_str(),
                    member.property.span.start,
                );
            }
            Expression::ComputedMemberExpression(member) => {
                if let Some(name) = literal(&member.expression) {
                    self.add(Form::Called, name, member.expression.span().start);
                }
            }
            _ => {}
        }
        walk::walk_call_expression(self, it);
    }
}

#[cfg(test)]
mod tests {
    use crate::outbound::typescript::read;

    fn found(source: &str) -> Vec<(usize, String)> {
        read(source, "src/ui/a.tsx").raw_html
    }

    #[test]
    fn the_attribute_of_react_is_found_on_an_element_and_as_a_key() {
        let source = "\
const a = <div dangerouslySetInnerHTML={{ __html: text }} />;
const b = React.createElement('div', { dangerouslySetInnerHTML: { __html: text } });
const c = <p {...{ 'dangerouslySetInnerHTML': html }} />;
const dangerouslySetInnerHTML = { __html: text };
const d = { dangerouslySetInnerHTML };
";
        let name = "dangerouslySetInnerHTML".to_string();
        assert_eq!(
            found(source),
            [
                (1, name.clone()),
                (2, name.clone()),
                (3, name.clone()),
                (5, name)
            ]
        );
    }

    #[test]
    fn an_assignment_to_the_html_of_an_element_is_found_in_every_form() {
        let source = "\
el.innerHTML = text;
el.outerHTML += text;
(el as any)['innerHTML'] = text;
ref.current!.innerHTML ||= text;
[el.innerHTML] = [text];
for (el.innerHTML of texts) {}
";
        assert_eq!(
            found(source),
            [
                (1, "innerHTML =".to_string()),
                (2, "outerHTML =".into()),
                (3, "innerHTML =".into()),
                (4, "innerHTML =".into()),
                (5, "innerHTML =".into()),
                (6, "innerHTML =".into()),
            ]
        );
    }

    #[test]
    fn a_call_of_the_method_is_found_on_its_line() {
        let source = "\
el.insertAdjacentHTML('beforeend', text);
el
  ?.insertAdjacentHTML('beforeend', text);
el['insertAdjacentHTML']('beforeend', text);
";
        let name = "insertAdjacentHTML()".to_string();
        assert_eq!(
            found(source),
            [(1, name.clone()), (3, name.clone()), (4, name)]
        );
    }

    #[test]
    fn what_reads_the_html_or_writes_text_passes() {
        let source = "\
const a = el.innerHTML;
el.textContent = text;
el.insertAdjacentText('beforeend', text);
const b = { innerHTML: text };
const c = <div title={text}>{text}</div>;
const d = { [dangerouslySetInnerHTML]: text };
type Props = { dangerouslySetInnerHTML?: { __html: string } };
function f({ dangerouslySetInnerHTML }: Props) {}
el[name] = text;
";
        assert_eq!(found(source), []);
    }
}
