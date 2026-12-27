//! Minimal, strict XML DOM + exclusive/inclusive canonicalization used by the
//! SAML 2.0 SP. It deliberately rejects DTD/entity expansion, bounds document
//! size/depth, and preserves namespace prefixes so XMLDSig verification can
//! operate on the exact signed content without a native libxml2 dependency.

use eghil_foundation::AppError;

const MAX_XML_BYTES: usize = 1024 * 1024;
const MAX_XML_DEPTH: usize = 64;
const MAX_XML_NODES: usize = 20_000;

#[derive(Debug, Clone)]
pub enum XmlChild {
    Element(usize),
    Text(String),
}

#[derive(Debug, Clone)]
pub struct XmlNode {
    pub id: usize,
    pub parent: Option<usize>,
    pub prefix: Option<String>,
    pub local: String,
    pub attrs: Vec<(String, String)>,
    pub ns_decls: Vec<(String, String)>,
    pub children: Vec<XmlChild>,
}

#[derive(Debug, Clone)]
pub struct Document {
    pub nodes: Vec<XmlNode>,
    pub root: usize,
}

pub fn parse(input: &str) -> Result<Document, AppError> {
    parse_bytes(input.as_bytes())
}

pub fn parse_bytes(input: &[u8]) -> Result<Document, AppError> {
    if input.is_empty() || input.len() > MAX_XML_BYTES {
        return Err(AppError::validation("XML document size is outside limits"));
    }
    let text = std::str::from_utf8(input)
        .map_err(|_| AppError::validation("XML document is not valid UTF-8"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut parser = Parser {
        bytes: text.as_bytes(),
        pos: 0,
        nodes: Vec::new(),
        depth: 0,
    };
    parser.parse_document()
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    nodes: Vec<XmlNode>,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn remaining(&self) -> &'a str {
        std::str::from_utf8(&self.bytes[self.pos..]).unwrap_or("")
    }

    fn starts_with(&self, pat: &str) -> bool {
        self.bytes[self.pos..].starts_with(pat.as_bytes())
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\r' | b'\n')
        {
            self.pos += 1;
        }
    }

    fn skip_misc(&mut self) -> Result<(), AppError> {
        loop {
            self.skip_ws();
            if self.starts_with("<?") {
                let end = find_sub(&self.bytes[self.pos..], b"?>").ok_or_else(|| {
                    AppError::validation("unterminated XML processing instruction")
                })?;
                self.pos += end + 2;
            } else if self.starts_with("<!--") {
                let end = find_sub(&self.bytes[self.pos..], b"-->")
                    .ok_or_else(|| AppError::validation("unterminated XML comment"))?;
                self.pos += end + 3;
            } else {
                break;
            }
        }
        Ok(())
    }

    fn parse_document(&mut self) -> Result<Document, AppError> {
        self.skip_misc()?;
        if self.remaining().to_ascii_uppercase().contains("<!DOCTYPE")
            || self.remaining().to_ascii_uppercase().contains("<!ENTITY")
        {
            return Err(AppError::validation(
                "DOCTYPE/ENTITY declarations are not permitted in SAML XML",
            ));
        }
        if !self.starts_with("<") || self.starts_with("</") {
            return Err(AppError::validation("XML document has no root element"));
        }
        let root = self.parse_element(None)?;
        self.skip_misc()?;
        if self.pos != self.bytes.len() {
            return Err(AppError::validation("trailing content after XML root"));
        }
        Ok(Document {
            nodes: std::mem::take(&mut self.nodes),
            root,
        })
    }

    fn parse_name(&mut self) -> Result<String, AppError> {
        let start = self.pos;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':') {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(AppError::validation("XML: expected a name"));
        }
        Ok(std::str::from_utf8(&self.bytes[start..self.pos])
            .unwrap_or("")
            .to_string())
    }

    fn parse_attr_value(&mut self) -> Result<String, AppError> {
        let quote = *self
            .bytes
            .get(self.pos)
            .ok_or_else(|| AppError::validation("XML: unterminated attribute"))?;
        if quote != b'"' && quote != b'\'' {
            return Err(AppError::validation("XML: attribute must be quoted"));
        }
        self.pos += 1;
        let start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos] != quote {
            if self.bytes[self.pos] == b'<' {
                return Err(AppError::validation(
                    "XML: '<' is not allowed in attributes",
                ));
            }
            self.pos += 1;
        }
        if self.pos >= self.bytes.len() {
            return Err(AppError::validation("XML: unterminated attribute value"));
        }
        let raw = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| AppError::validation("XML: invalid UTF-8 in attribute"))?;
        self.pos += 1;
        decode_entities(raw)
    }

    fn parse_element(&mut self, parent: Option<usize>) -> Result<usize, AppError> {
        if self.depth >= MAX_XML_DEPTH {
            return Err(AppError::validation("XML nesting limit exceeded"));
        }
        if self.nodes.len() >= MAX_XML_NODES {
            return Err(AppError::validation("XML node limit exceeded"));
        }
        if !self.starts_with("<") || self.starts_with("</") {
            return Err(AppError::validation("XML: expected element start"));
        }
        self.pos += 1;
        let qname = self.parse_name()?;
        let (prefix, local) = split_qname(&qname);
        let mut attrs = Vec::new();
        let mut ns_decls = Vec::new();
        loop {
            self.skip_ws();
            if self.starts_with("/>") {
                self.pos += 2;
                let id = self.nodes.len();
                self.nodes.push(XmlNode {
                    id,
                    parent,
                    prefix,
                    local,
                    attrs,
                    ns_decls,
                    children: Vec::new(),
                });
                return Ok(id);
            }
            if self.starts_with(">") {
                self.pos += 1;
                break;
            }
            if self.pos >= self.bytes.len() {
                return Err(AppError::validation("XML: unterminated start tag"));
            }
            let attr_name = self.parse_name()?;
            self.skip_ws();
            if self.pos >= self.bytes.len() || self.bytes[self.pos] != b'=' {
                return Err(AppError::validation("XML: attribute missing '='"));
            }
            self.pos += 1;
            self.skip_ws();
            let value = self.parse_attr_value()?;
            if attr_name == "xmlns" {
                ns_decls.push((String::new(), value));
            } else if let Some(prefix) = attr_name.strip_prefix("xmlns:") {
                if prefix.is_empty() || prefix == "xmlns" {
                    return Err(AppError::validation("XML: invalid namespace declaration"));
                }
                ns_decls.push((prefix.to_string(), value));
            } else {
                if attrs.iter().any(|(name, _)| name == &attr_name) {
                    return Err(AppError::validation("XML: duplicate attribute"));
                }
                attrs.push((attr_name, value));
            }
        }
        let id = self.nodes.len();
        self.nodes.push(XmlNode {
            id,
            parent,
            prefix,
            local,
            attrs,
            ns_decls,
            children: Vec::new(),
        });
        self.depth += 1;
        let mut children = Vec::new();
        loop {
            if self.pos >= self.bytes.len() {
                return Err(AppError::validation("XML: unexpected end of document"));
            }
            if self.starts_with("</") {
                self.pos += 2;
                let closing = self.parse_name()?;
                self.skip_ws();
                if !self.starts_with(">") {
                    return Err(AppError::validation("XML: malformed closing tag"));
                }
                self.pos += 1;
                if closing != qname {
                    return Err(AppError::validation("XML: mismatched closing tag"));
                }
                break;
            } else if self.starts_with("<!--") {
                let end = find_sub(&self.bytes[self.pos..], b"-->")
                    .ok_or_else(|| AppError::validation("XML: unterminated comment"))?;
                self.pos += end + 3;
            } else if self.starts_with("<![CDATA[") {
                let body_start = self.pos + 9;
                let end = find_sub(&self.bytes[body_start..], b"]]>")
                    .ok_or_else(|| AppError::validation("XML: unterminated CDATA"))?;
                let text = std::str::from_utf8(&self.bytes[body_start..body_start + end])
                    .map_err(|_| AppError::validation("XML: invalid UTF-8 in CDATA"))?;
                children.push(XmlChild::Text(text.to_string()));
                self.pos = body_start + end + 3;
            } else if self.starts_with("<?") {
                let end = find_sub(&self.bytes[self.pos..], b"?>").ok_or_else(|| {
                    AppError::validation("XML: unterminated processing instruction")
                })?;
                self.pos += end + 2;
            } else if self.starts_with("<!") {
                return Err(AppError::validation(
                    "XML declarations such as DOCTYPE/ENTITY are not permitted",
                ));
            } else if self.starts_with("<") {
                let child = self.parse_element(Some(id))?;
                children.push(XmlChild::Element(child));
            } else {
                let start = self.pos;
                while self.pos < self.bytes.len() && self.bytes[self.pos] != b'<' {
                    self.pos += 1;
                }
                let raw = std::str::from_utf8(&self.bytes[start..self.pos])
                    .map_err(|_| AppError::validation("XML: invalid UTF-8 in text"))?;
                let decoded = decode_entities(raw)?;
                if !decoded.is_empty() {
                    children.push(XmlChild::Text(decoded));
                }
            }
        }
        self.depth -= 1;
        self.nodes[id].children = children;
        Ok(id)
    }
}

fn split_qname(name: &str) -> (Option<String>, String) {
    match name.split_once(':') {
        Some((prefix, local)) if !prefix.is_empty() && !local.is_empty() => {
            (Some(prefix.to_string()), local.to_string())
        }
        _ => (None, name.to_string()),
    }
}

fn find_sub(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn decode_entities(raw: &str) -> Result<String, AppError> {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        if ch != '&' {
            out.push(ch);
            continue;
        }
        let rest = &raw[index + 1..];
        let Some(end) = rest.find(';') else {
            return Err(AppError::validation("XML: unterminated entity reference"));
        };
        if end > 16 {
            return Err(AppError::validation("XML: entity reference too long"));
        }
        let entity = &rest[..end];
        match entity {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            other if other.starts_with("#x") || other.starts_with("#X") => {
                let code = u32::from_str_radix(&other[2..], 16)
                    .map_err(|_| AppError::validation("XML: invalid numeric entity"))?;
                let ch = char::from_u32(code)
                    .filter(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
                    .ok_or_else(|| AppError::validation("XML: invalid character reference"))?;
                out.push(ch);
            }
            other if other.starts_with('#') => {
                let code = other[1..]
                    .parse::<u32>()
                    .map_err(|_| AppError::validation("XML: invalid numeric entity"))?;
                let ch = char::from_u32(code)
                    .filter(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
                    .ok_or_else(|| AppError::validation("XML: invalid character reference"))?;
                out.push(ch);
            }
            _ => return Err(AppError::validation("XML: undeclared entity reference")),
        }
        // advance the iterator past the consumed entity
        while let Some((i, _)) = chars.peek() {
            if *i <= index + 1 + end {
                chars.next();
            } else {
                break;
            }
        }
    }
    Ok(out)
}

fn escape_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#xD;"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_attr(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#x9;"),
            '\n' => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            _ => out.push(ch),
        }
    }
    out
}

impl Document {
    pub fn node(&self, id: usize) -> &XmlNode {
        &self.nodes[id]
    }

    pub fn qname(&self, id: usize) -> String {
        let node = &self.nodes[id];
        match &node.prefix {
            Some(prefix) => format!("{prefix}:{}", node.local),
            None => node.local.clone(),
        }
    }

    pub fn attr(&self, id: usize, name: &str) -> Option<&str> {
        self.nodes[id]
            .attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn attr_local(&self, id: usize, local: &str) -> Option<&str> {
        self.nodes[id]
            .attrs
            .iter()
            .find(|(key, _)| key == local || key.ends_with(&format!(":{local}")))
            .map(|(_, value)| value.as_str())
    }

    pub fn child_elements(&self, id: usize) -> Vec<usize> {
        self.nodes[id]
            .children
            .iter()
            .filter_map(|child| match child {
                XmlChild::Element(node) => Some(*node),
                XmlChild::Text(_) => None,
            })
            .collect()
    }

    pub fn children_named(&self, id: usize, local: &str) -> Vec<usize> {
        self.child_elements(id)
            .into_iter()
            .filter(|child| self.nodes[*child].local == local)
            .collect()
    }

    pub fn first_child(&self, id: usize, local: &str) -> Option<usize> {
        self.children_named(id, local).into_iter().next()
    }

    pub fn descendants(&self, id: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut stack = vec![id];
        while let Some(current) = stack.pop() {
            out.push(current);
            for child in self.child_elements(current).into_iter().rev() {
                stack.push(child);
            }
        }
        out
    }

    pub fn find_first(&self, id: usize, local: &str) -> Option<usize> {
        self.descendants(id)
            .into_iter()
            .find(|node| self.nodes[*node].local == local)
    }

    pub fn text_of(&self, id: usize) -> String {
        let mut out = String::new();
        for child in &self.nodes[id].children {
            match child {
                XmlChild::Text(text) => out.push_str(text),
                XmlChild::Element(node) => out.push_str(&self.text_of(*node)),
            }
        }
        out
    }

    pub fn trimmed_text(&self, id: usize) -> String {
        self.text_of(id).trim().to_string()
    }

    /// Find the element carrying an `ID` attribute equal to `id_value`.
    pub fn find_by_id_attr(&self, id_value: &str) -> Option<usize> {
        self.nodes
            .iter()
            .find(|node| {
                node.attrs
                    .iter()
                    .find(|(key, _)| key == "ID" || key == "Id" || key == "id")
                    .is_some_and(|(_, value)| value == id_value)
            })
            .map(|node| node.id)
    }

    /// Canonical XML 1.0 / Exclusive C14N serialization for the subtree.
    pub fn canonicalize(&self, id: usize, exclusive: bool) -> String {
        self.canonicalize_excluding(id, exclusive, &[])
    }

    pub fn canonicalize_excluding(&self, id: usize, exclusive: bool, excluded: &[usize]) -> String {
        let excluded: std::collections::BTreeSet<usize> = excluded.iter().copied().collect();
        let mut out = String::new();
        let mut rendered = std::collections::BTreeMap::new();
        self.canonicalize_into(id, exclusive, &excluded, &mut rendered, &mut out);
        out
    }

    fn in_scope_namespaces(&self, id: usize) -> std::collections::BTreeMap<String, String> {
        let mut chain = Vec::new();
        let mut current = Some(id);
        while let Some(node_id) = current {
            chain.push(node_id);
            current = self.nodes[node_id].parent;
        }
        chain.reverse();
        let mut namespaces = std::collections::BTreeMap::new();
        for node_id in chain {
            for (prefix, uri) in &self.nodes[node_id].ns_decls {
                if uri.is_empty() {
                    namespaces.remove(prefix);
                } else {
                    namespaces.insert(prefix.clone(), uri.clone());
                }
            }
        }
        namespaces
    }

    fn canonicalize_into(
        &self,
        id: usize,
        exclusive: bool,
        excluded: &std::collections::BTreeSet<usize>,
        rendered: &mut std::collections::BTreeMap<String, String>,
        out: &mut String,
    ) {
        if excluded.contains(&id) {
            return;
        }
        let node = &self.nodes[id];
        let in_scope = self.in_scope_namespaces(id);
        let element_prefix = node.prefix.clone().unwrap_or_default();
        let mut required_prefixes = std::collections::BTreeSet::new();
        required_prefixes.insert(element_prefix.clone());
        for (attr_name, _) in &node.attrs {
            if let Some((prefix, _)) = attr_name.split_once(':') {
                required_prefixes.insert(prefix.to_string());
            }
        }
        let mut to_emit: Vec<(String, String)> = if exclusive {
            required_prefixes
                .iter()
                .filter(|prefix| prefix.as_str() != "xml")
                .filter_map(|prefix| {
                    in_scope
                        .get(prefix)
                        .filter(|uri| rendered.get(prefix.as_str()) != Some(*uri))
                        .map(|uri| (prefix.clone(), uri.clone()))
                })
                .collect()
        } else {
            in_scope
                .iter()
                .filter(|(prefix, uri)| rendered.get(*prefix) != Some(*uri))
                .map(|(prefix, uri)| (prefix.clone(), uri.clone()))
                .collect()
        };
        to_emit.sort_by(|a, b| {
            let key = |prefix: &str| {
                if prefix.is_empty() {
                    String::new()
                } else {
                    format!("1{prefix}")
                }
            };
            key(&a.0).cmp(&key(&b.0))
        });
        out.push('<');
        out.push_str(&self.qname(id));
        let mut previous_ns = Vec::with_capacity(to_emit.len());
        for (prefix, uri) in &to_emit {
            previous_ns.push((prefix.clone(), rendered.insert(prefix.clone(), uri.clone())));
            if prefix.is_empty() {
                out.push_str(" xmlns=\"");
            } else {
                out.push_str(&format!(" xmlns:{prefix}=\""));
            }
            out.push_str(&escape_attr(uri));
            out.push('"');
        }
        let mut attrs: Vec<(&str, &str, String, String)> = node
            .attrs
            .iter()
            .map(|(name, value)| {
                let (ns_uri, local) = match name.split_once(':') {
                    Some((prefix, local)) => {
                        let uri = if prefix == "xml" {
                            "http://www.w3.org/XML/1998/namespace".to_string()
                        } else {
                            in_scope.get(prefix).cloned().unwrap_or_default()
                        };
                        (uri, local.to_string())
                    }
                    None => (String::new(), name.clone()),
                };
                (name.as_str(), value.as_str(), ns_uri, local)
            })
            .collect();
        attrs.sort_by(|a, b| (a.2.as_str(), a.3.as_str()).cmp(&(b.2.as_str(), b.3.as_str())));
        for (name, value, _, _) in attrs {
            out.push(' ');
            out.push_str(name);
            out.push_str("=\"");
            out.push_str(&escape_attr(value));
            out.push('"');
        }
        let has_children = !node.children.is_empty();
        if !has_children {
            out.push_str("></");
            out.push_str(&self.qname(id));
            out.push('>');
        } else {
            out.push('>');
            for child in &node.children {
                match child {
                    XmlChild::Text(text) => out.push_str(&escape_text(text)),
                    XmlChild::Element(child_id) => {
                        if !excluded.contains(child_id) {
                            self.canonicalize_into(*child_id, exclusive, excluded, rendered, out)
                        }
                    }
                }
            }
            out.push_str("</");
            out.push_str(&self.qname(id));
            out.push('>');
        }
        // Restore the namespace map to the parent's view.
        for (prefix, old) in previous_ns {
            match old {
                Some(previous) => {
                    rendered.insert(prefix, previous);
                }
                None => {
                    rendered.remove(&prefix);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_namespaced_saml_like_tree() {
        let xml = r#"<?xml version="1.0"?>
        <samlp:Response xmlns:samlp="urn:oasis:names:tc:SAML:2.0:protocol" xmlns:saml="urn:oasis:names:tc:SAML:2.0:assertion" ID="_r1">
          <saml:Issuer>https://idp.example.test</saml:Issuer>
          <saml:Assertion ID="_a1"><saml:Subject><saml:NameID>a@example.test</saml:NameID></saml:Subject></saml:Assertion>
        </samlp:Response>"#;
        let doc = parse(xml).unwrap();
        assert_eq!(doc.node(doc.root).local, "Response");
        assert_eq!(doc.attr(doc.root, "ID"), Some("_r1"));
        let issuer = doc.find_first(doc.root, "Issuer").unwrap();
        assert_eq!(doc.trimmed_text(issuer), "https://idp.example.test");
        assert!(doc.find_by_id_attr("_a1").is_some());
    }

    #[test]
    fn rejects_doctype_entities_and_mismatched_tags() {
        assert!(parse("<!DOCTYPE foo><foo/>").is_err());
        assert!(parse("<a><b></a></b>").is_err());
        assert!(parse("<a x=1/>").is_err());
        assert!(parse("<a>&unknown;</a>").is_err());
    }

    #[test]
    fn canonicalization_escapes_and_sorts() {
        let doc = parse(r#"<a z="1" a="x&amp;y"><b>text &lt; ok</b></a>"#).unwrap();
        let c14n = doc.canonicalize(doc.root, true);
        assert_eq!(c14n, r#"<a a="x&amp;y" z="1"><b>text &lt; ok</b></a>"#);
    }
}
