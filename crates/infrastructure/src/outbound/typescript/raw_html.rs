//! Where a TypeScript or JavaScript file puts a string into the page as HTML by a form the syntax shows, for
//! `domain::raw_html`, which says which names count ([`written`], [`called_with`]): the attribute of a JSX element,
//! the key of an object, the property an assignment writes, and the method a call calls with its first argument.
//!
//! - **A key** is one with a static name: an identifier, a string, a template without expressions, and a shorthand
//!   (`{ name }`). A computed key (`{ [name]: x }`) is built at run time.
//! - **An assignment** is any target that is a member: `a.name = x`, `a.name += x`, `a["name"] = x`, and a member in a
//!   destructuring (`[a.name] = xs`) or at the head of a `for`.
//! - **A call** is of a member, `a.name(x)`, `a?.name(x)` and `a["name"](x)`. A method taken as a value and called
//!   another way (`a.name.call(a, x)`) is not seen. Its first argument is read when it is a literal string (a string,
//!   a template without expressions), for the methods that write HTML only when it names what they write
//!   (`a.setAttribute("srcdoc", x)`); one spread or built at run time is not seen.
//!
//! The functions of the global `document` are read from the uses (`uses.rs`), not here: only the scopes tell the
//! global from a name of the file.

use oxc_ast::ast::{
    CallExpression, Expression, JSXAttribute, JSXAttributeName, ObjectProperty, Program,
    SimpleAssignmentTarget,
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::GetSpan;

use domain::raw_html::{Form, called_with, written};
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
    /// The file writes HTML at `at`, when the rule names what is written there (`what`).
    fn add(&mut self, what: Option<String>, at: u32) {
        if let Some(what) = what {
            self.found.push((line_of(self.source, at as usize), what));
        }
    }
}

impl<'a> Visit<'a> for Reader<'_> {
    fn visit_jsx_attribute(&mut self, it: &JSXAttribute<'a>) {
        if let JSXAttributeName::Identifier(name) = &it.name {
            self.add(
                written(Form::Attribute, name.name.as_str()),
                name.span.start,
            );
        }
        walk::walk_jsx_attribute(self, it);
    }

    fn visit_object_property(&mut self, it: &ObjectProperty<'a>) {
        if !it.computed
            && let Some(name) = it.key.static_name()
        {
            self.add(written(Form::Key, &name), it.key.span().start);
        }
        walk::walk_object_property(self, it);
    }

    fn visit_simple_assignment_target(&mut self, it: &SimpleAssignmentTarget<'a>) {
        match it {
            SimpleAssignmentTarget::StaticMemberExpression(member) => {
                self.add(
                    written(Form::Assigned, member.property.name.as_str()),
                    member.property.span.start,
                );
            }
            SimpleAssignmentTarget::ComputedMemberExpression(member) => {
                if let Some(name) = literal(&member.expression) {
                    self.add(
                        written(Form::Assigned, name),
                        member.expression.span().start,
                    );
                }
            }
            _ => {}
        }
        walk::walk_simple_assignment_target(self, it);
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        let method = match &it.callee {
            Expression::StaticMemberExpression(member) => {
                Some((member.property.name.as_str(), member.property.span.start))
            }
            Expression::ComputedMemberExpression(member) => {
                literal(&member.expression).map(|name| (name, member.expression.span().start))
            }
            _ => None,
        };
        if let Some((name, at)) = method {
            self.add(written(Form::Called, name), at);
            let first = it
                .arguments
                .first()
                .and_then(|argument| argument.as_expression())
                .and_then(literal);
            self.add(first.and_then(|first| called_with(name, first)), at);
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
    fn a_call_that_names_html_in_its_first_argument_is_found() {
        let source = "\
frame.setAttribute('srcdoc', text);
frame?.setAttribute(\"srcDoc\", text);
frame['setAttribute'](`srcdoc`, text);
document.execCommand('insertHTML', false, text);
frame.contentDocument!.execCommand('inserthtml', false, text);
";
        let srcdoc = "setAttribute(\"srcdoc\")".to_string();
        let insert = "execCommand(\"insertHTML\")".to_string();
        assert_eq!(
            found(source),
            [
                (1, srcdoc.clone()),
                (2, srcdoc.clone()),
                (3, srcdoc),
                (4, insert.clone()),
                (5, insert)
            ]
        );
    }

    #[test]
    fn a_call_whose_first_argument_names_no_html_passes() {
        let source = "\
frame.setAttribute('src', url);
frame.setAttribute(name, text);
frame.setAttribute(`${'srcdoc'}`, text);
frame.setAttribute(...['srcdoc', text]);
frame.getAttribute('srcdoc');
document.execCommand('insertText', false, text);
document.execCommand(command, false, text);
setAttribute('srcdoc', text);
";
        assert_eq!(found(source), []);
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
