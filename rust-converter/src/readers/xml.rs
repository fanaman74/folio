//! A tiny wrapper over quick-xml that turns a document into a flat list of
//! start, end and text events, with entities already resolved.

use anyhow::{Context, Result};
use quick_xml::events::Event;
use quick_xml::Reader;

pub enum Ev {
    /// Local element name (without prefix) and its attributes as (full name, value).
    Start(String, Vec<(String, String)>),
    End(String),
    Text(String),
}

pub fn events(xml: &str) -> Result<Vec<Ev>> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut out = Vec::new();
    loop {
        match reader.read_event().context("The document's XML could not be read")? {
            Event::Start(e) => out.push(Ev::Start(local(e.local_name().as_ref()), attrs(&e))),
            Event::Empty(e) => {
                let name = local(e.local_name().as_ref());
                out.push(Ev::Start(name.clone(), attrs(&e)));
                out.push(Ev::End(name));
            }
            Event::End(e) => out.push(Ev::End(local(e.local_name().as_ref()))),
            Event::Text(t) => push_text(&mut out, &t.into_inner()),
            Event::CData(t) => push_text(&mut out, &t.into_inner()),
            Event::GeneralRef(r) => {
                let resolved = match r.resolve_char_ref() {
                    Ok(Some(c)) => c.to_string(),
                    _ => match r.into_inner().as_ref() {
                        "amp" => "&".into(),
                        "lt" => "<".into(),
                        "gt" => ">".into(),
                        "quot" => "\"".into(),
                        "apos" => "'".into(),
                        _ => String::new(),
                    },
                };
                push_text(&mut out, &resolved);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(out)
}

fn push_text(out: &mut Vec<Ev>, s: &str) {
    if s.is_empty() {
        return;
    }
    if let Some(Ev::Text(prev)) = out.last_mut() {
        prev.push_str(s);
    } else {
        out.push(Ev::Text(s.to_string()));
    }
}

fn local(name: &str) -> String {
    name.to_string()
}

fn attrs(e: &quick_xml::events::BytesStart) -> Vec<(String, String)> {
    e.attributes()
        .flatten()
        .map(|a| {
            let key = a.key.as_ref().to_string();
            let value = a.normalized_value(quick_xml::XmlVersion::Implicit1_0).map(|v| v.into_owned()).unwrap_or_default();
            (key, value)
        })
        .collect()
}

/// Looks up an attribute by its full name (for example `w:val`).
pub fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}
