//! the structure of the document in the PDF: marked content on the pages,
//! and the tree of elements it belongs to (tagged PDF)

use std::collections::HashMap;
use std::fmt::Write as _;
use std::rc::Rc;

use super::document::Document;
use super::navigation::{fmt_milli, text_string};
use crate::typeset::{Element, Link};

/// what is in an element, in reading order
#[derive(Clone, Copy)]
enum Kid {
    Element(usize),
    /// marked content: the page's object and the number there
    Content(usize, usize),
    /// a link's area
    Area(usize, usize),
}

struct Node {
    kind: &'static str,
    parent: usize,
    kids: Vec<Kid>,
    alt: Option<String>,
    actual: Option<String>,
    attributes: String,
}

/// the elements, with what is on the pages of each
pub struct Tags {
    nodes: Vec<Node>,
    /// a link in an element is an element of its own
    links: HashMap<(usize, *const Link), usize>,
    /// the elements the links' areas belong to
    areas: Vec<usize>,
}

impl Tags {
    pub fn new(elements: &[Element]) -> Tags {
        let node = |e: &Element| Node {
            kind: e.kind,
            parent: 0,
            kids: e.kids.iter().map(|k| Kid::Element(*k)).collect(),
            alt: e.alt.clone(),
            actual: e.actual.clone(),
            attributes: e.attributes.to_string(),
        };
        let mut nodes: Vec<Node> = elements.iter().map(node).collect();
        for (i, e) in elements.iter().enumerate() {
            for k in &e.kids {
                nodes[*k].parent = i;
            }
        }
        Tags { nodes, links: HashMap::new(), areas: Vec::new() }
    }

    /// marks what follows on the page as part of an element (0: of none);
    /// returns the operator
    pub fn begin(&mut self, out: &mut Document, page: usize, tag: usize) -> String {
        if tag == 0 {
            return "/Artifact BMC".into();
        }
        let p = &mut out.pages[page];
        let n = p.marked.len();
        p.marked.push(tag);
        let node = &mut self.nodes[tag];
        let kid = Kid::Content(p.obj_num, n);
        // a picture comes before its caption
        let at = node.kids.iter().position(|k| matches!(k, Kid::Element(_))).filter(|_| node.kind == "Figure").unwrap_or(node.kids.len());
        node.kids.insert(at, kid);
        format!("/{} <</MCID {n}>> BDC", node.kind)
    }

    /// the element of a link within another
    pub fn link(&mut self, tag: usize, link: &Rc<Link>) -> usize {
        if tag == 0 {
            return 0;
        }
        let next = self.nodes.len();
        let e = *self.links.entry((tag, Rc::as_ptr(link))).or_insert(next);
        if e == next {
            self.nodes.push(Node { kind: "Link", parent: tag, kids: Vec::new(), alt: None, actual: None, attributes: String::new() });
            self.nodes[tag].kids.push(Kid::Element(e));
        }
        e
    }

    /// the number of the next link's area in the tree of parents
    pub fn next_area(&self, pages: usize) -> usize {
        // (the pages have the first ones: `add_page` counts them)
        pages + self.areas.len()
    }

    pub fn area(&mut self, link: usize, page: usize, annotation: usize) {
        self.areas.push(link);
        self.nodes[link].kids.push(Kid::Area(page, annotation));
    }

    /// where a picture is on its page: left, bottom, right, top
    pub fn place(&mut self, tag: usize, b: [i64; 4]) {
        if tag > 0 {
            let b = b.map(fmt_milli);
            self.nodes[tag].attributes = format!("/O /Layout /Placement /Block /BBox [{} {} {} {}]", b[0], b[1], b[2], b[3]);
        }
    }

    /// leaves out what has nothing in it; a table keeps its empty cells
    fn prune(&mut self) {
        // (what is in an element comes after it in the list)
        let mut keep = vec![true; self.nodes.len()];
        for i in (0..self.nodes.len()).rev() {
            let n = &mut self.nodes[i];
            n.kids.retain(|k| if let Kid::Element(e) = k { keep[*e] } else { true });
            keep[i] = !n.kids.is_empty() || matches!(n.kind, "TH" | "TD");
        }
    }

    /// the tree, and what the catalog has to say about it
    pub fn finish(mut self, out: &mut Document) -> String {
        self.prune();
        // the elements still in the tree, in reading order, and their objects
        let mut order = Vec::new();
        let mut stack = vec![0];
        while let Some(i) = stack.pop() {
            order.push(i);
            stack.extend(self.nodes[i].kids.iter().rev().filter_map(|k| if let Kid::Element(e) = k { Some(*e) } else { None }));
        }
        let root = out.next_obj_num();
        let mut object = vec![0; self.nodes.len()];
        for (n, i) in order.iter().enumerate() {
            object[*i] = root + 1 + n;
        }
        // from what is on a page to its element
        let mut parents = String::new();
        for (n, p) in out.pages.iter().enumerate().filter(|(_, p)| !p.marked.is_empty()) {
            let _ = write!(parents, "{n} [");
            for (k, e) in p.marked.iter().enumerate() {
                let _ = write!(parents, "{}{} 0 R", if k > 0 { " " } else { "" }, object[*e]);
            }
            parents.push_str("]\n");
        }
        let pages = out.pages.len();
        for (k, e) in self.areas.iter().enumerate() {
            let _ = writeln!(parents, "{} {} 0 R", pages + k, object[*e]);
        }
        let notes: Vec<usize> = order.iter().copied().filter(|i| self.nodes[*i].kind == "Note").collect();
        let id = |i: usize| notes.binary_search_by_key(&object[i], |n| object[*n]).map(|n| format!("(note-{:06})", n + 1));
        let mut ids = String::new();
        for i in &notes {
            let _ = write!(ids, "{} {} 0 R ", id(*i).unwrap_or_default(), object[*i]);
        }
        let ids = if ids.is_empty() { ids } else { format!(" /IDTree <</Names [{ids}]>>") };
        let last = root + order.len();
        out.add_packed(format!("<</Type /StructTreeRoot /K {} 0 R /ParentTree {} 0 R /ParentTreeNextKey {}{ids}>>", root + 1, last + 1, pages + self.areas.len()));
        for i in &order {
            let n = &self.nodes[*i];
            let page = n.kids.iter().find_map(|k| if let Kid::Content(p, _) | Kid::Area(p, _) = k { Some(*p) } else { None });
            let mut s = format!("<</S /{} /P {} 0 R", n.kind, if *i == 0 { root } else { object[n.parent] });
            if let Some(p) = page {
                let _ = write!(s, " /Pg {p} 0 R");
            }
            if let Ok(id) = id(*i) {
                let _ = write!(s, " /ID {id}");
            }
            if let Some(t) = &n.alt {
                let _ = write!(s, " /Alt {}", text_string(t));
            }
            if let Some(t) = &n.actual {
                let _ = write!(s, " /ActualText {}", text_string(t));
            }
            if !n.attributes.is_empty() {
                let _ = write!(s, " /A <<{}>>", n.attributes);
            }
            s.push_str(" /K [");
            for (k, kid) in n.kids.iter().enumerate() {
                if k > 0 {
                    s.push(' ');
                }
                let _ = match kid {
                    Kid::Element(e) => write!(s, "{} 0 R", object[*e]),
                    Kid::Content(p, m) if Some(*p) == page => write!(s, "{m}"),
                    Kid::Content(p, m) => write!(s, "<</Type /MCR /Pg {p} 0 R /MCID {m}>>"),
                    Kid::Area(p, a) => write!(s, "<</Type /OBJR /Pg {p} 0 R /Obj {a} 0 R>>"),
                };
            }
            s.push_str("]>>");
            out.add_packed(s);
        }
        let tree = out.add_packed(format!("<</Nums [\n{parents}]>>"));
        debug_assert_eq!(tree, last + 1);
        format!("/MarkInfo <</Marked true>>\n/StructTreeRoot {root} 0 R\n")
    }
}
