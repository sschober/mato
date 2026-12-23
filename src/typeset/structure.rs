//! what the parts of a document are: headings, paragraphs, lists, tables
//! and so on, as a tree in reading order. The lines on the pages name the
//! element they belong to; the PDF has the tree beside its pages, for
//! screen readers and for programs that take the text out again.

/// a part of the document
#[derive(Debug, Clone, Default)]
pub struct Element {
    /// PDF's name for it: `H1`, `P`, `L`, `Table`, ...
    pub kind: &'static str,
    /// the elements in it, in reading order
    pub kids: Vec<usize>,
    /// a picture in words
    pub alt: Option<String>,
    /// the text a drawing stands for
    pub actual: Option<String>,
    /// more about it, as PDF has it
    pub attributes: std::borrow::Cow<'static, str>,
}

/// the elements of a document; the first is the document itself. Its
/// number, 0, marks what belongs to no element, such as rules and page
/// numbers.
#[derive(Debug)]
pub struct Structure {
    pub elements: Vec<Element>,
    /// the elements around the one being added
    within: Vec<usize>,
    /// notes: they follow the paragraph they are in
    notes: Vec<usize>,
}

impl Default for Structure {
    fn default() -> Self {
        Structure { elements: vec![Element { kind: "Document", ..Element::default() }], within: vec![0], notes: Vec::new() }
    }
}

const HEADINGS: [&str; 6] = ["H1", "H2", "H3", "H4", "H5", "H6"];

/// a heading's element, level 0 being the highest
pub fn heading(level: u8) -> &'static str {
    HEADINGS[usize::from(level).min(5)]
}

impl Structure {
    /// a new element in the current one
    pub fn add(&mut self, kind: &'static str) -> usize {
        self.add_to(self.within[self.within.len() - 1], kind)
    }

    pub fn add_to(&mut self, parent: usize, kind: &'static str) -> usize {
        self.elements.push(Element { kind, ..Element::default() });
        let e = self.elements.len() - 1;
        self.elements[parent].kids.push(e);
        e
    }

    /// what is added from here on is in a new element
    pub fn open(&mut self, kind: &'static str) -> usize {
        let e = self.add(kind);
        self.within.push(e);
        e
    }

    /// a list; one within another belongs to the item above it
    pub fn open_list(&mut self) -> usize {
        let last = |e: usize| self.elements[e].kids.last().copied();
        let around = self.within[self.within.len() - 1];
        let item = Some(around).filter(|e| self.elements[*e].kind == "L").and_then(last);
        let body = item.and_then(last).filter(|e| self.elements[*e].kind == "LBody");
        let e = self.add_to(body.unwrap_or(around), "L");
        self.within.push(e);
        e
    }

    pub fn close(&mut self) {
        self.within.pop();
    }

    /// is the current element one of these?
    pub fn is_in(&self, kind: &str) -> bool {
        self.elements[self.within[self.within.len() - 1]].kind == kind
    }

    /// a note, which gets its place by `place_notes`
    pub fn note(&mut self) -> usize {
        self.elements.push(Element { kind: "Note", ..Element::default() });
        self.notes.push(self.elements.len() - 1);
        self.elements.len() - 1
    }

    /// the notes so far belong here
    pub fn place_notes(&mut self) {
        let notes = std::mem::take(&mut self.notes);
        self.elements[self.within[self.within.len() - 1]].kids.extend(notes);
    }

    /// a caption is the first part of what it is about
    pub fn caption(&mut self, of: usize) -> usize {
        self.elements.push(Element { kind: "Caption", ..Element::default() });
        let e = self.elements.len() - 1;
        let old: Vec<usize> = self.elements[of].kids.iter().copied().filter(|k| self.elements[*k].kind != "Caption").collect();
        self.elements[of].kids = std::iter::once(e).chain(old).collect();
        e
    }
}
