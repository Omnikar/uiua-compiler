use itertools::Itertools;
use std::collections::HashMap;
use std::rc::Rc;

pub struct Graph {
    nodes: HashMap<Rc<str>, Node>,
    edges: Vec<Edge>,
}
impl Graph {
    pub fn new() -> Self {
        Self {
            nodes: HashMap::new(),
            edges: Vec::new(),
        }
    }
    pub fn add_node(&mut self, label: String, id: impl Into<Rc<str>>) -> Rc<str> {
        let id = id.into();
        if self.nodes.contains_key(&*id) {
            self.add_node(label, format!("{id}0"))
        } else {
            self.nodes.insert(
                id.clone(),
                Node {
                    label,
                    side_ports: 0,
                    has_center_connection: false,
                    id: id.clone(),
                    adicity: 0,
                },
            );
            id
        }
    }
    pub fn add_edge(
        &mut self,
        from: impl Into<Rc<str>>,
        to: impl Into<Rc<str>>,
        from_offset: isize,
        to_offset: isize,
    ) {
        let (from, to) = (from.into(), to.into());
        for (id, offset) in [(&from, from_offset), (&to, to_offset)] {
            let node = self.nodes.get_mut(id).unwrap();
            node.side_ports = node.side_ports.max(offset.unsigned_abs());
            node.has_center_connection |= offset == 0;
        }
        self.nodes.get_mut(&to).unwrap().adicity += 1;
        self.edges.push(Edge {
            from,
            to,
            from_offset,
            to_offset,
        });
    }
    pub fn dot_str(&self) -> String {
        #[expect(unstable_name_collisions)]
        let inner: String = self
            .nodes
            .values()
            .map(Node::dot_str)
            .chain(self.edges.iter().map(Edge::dot_str))
            .intersperse("\n".to_owned())
            .collect();
        format!(
            r##"
digraph structs {{
    rankdir=BT;
    bgcolor="#19232d";
    node [shape=plaintext, fontname="Uiua386", fontcolor="#d1daec", color="#d1daec"];
    edge [color="#d1daec" arrowsize=0.5];
    {inner}
}}
"##
        )
    }
}

struct Node {
    label: String,
    side_ports: usize,
    has_center_connection: bool,
    id: Rc<str>,
    adicity: usize,
}
impl Node {
    fn dot_str(&self) -> String {
        let mut cells = Vec::new();
        for i in (1..=self.side_ports).rev() {
            cells.push(format!(r#"<TD PORT="f_{i}"></TD>"#));
        }
        if self.has_center_connection || !self.label.is_empty() {
            cells.push(format!(r#"<TD PORT="f0">{}</TD>"#, self.label));
        }
        for i in 1..=self.side_ports {
            cells.push(format!(r#"<TD PORT="f{i}"></TD>"#));
        }
        format!(
            r#"
s{} [label=<
    <TABLE BORDER="0" CELLBORDER="{}" CELLSPACING="0" CELLPADDING="{}">
      <TR>{}</TR>
    </TABLE>>
    fontcolor="{}"
];
"#,
            self.id,
            u8::from(self.label.is_empty()),
            if self.label.is_empty() { 8 } else { 2 },
            cells.join(""),
            self.color()
        )
    }
    fn color(&self) -> String {
        "#".to_owned()
            + match self.adicity {
                0 => "ed5e6a",
                1 => "95d16a",
                2 => "54b0fc",
                3 => "8078f1",
                4 => "f590c8",
                5 => "f870a0",
                _ => "ff5080",
            }
    }
}

struct Edge {
    from: Rc<str>,
    to: Rc<str>,
    from_offset: isize,
    to_offset: isize,
}
impl Edge {
    fn dot_str(&self) -> String {
        format!(
            "s{}:f{} -> s{}:f{};",
            self.from,
            pos_str(self.from_offset),
            self.to,
            pos_str(self.to_offset)
        )
    }
}

fn pos_str(x: isize) -> String {
    if x < 0 {
        format!("_{}", x.abs())
    } else {
        x.to_string()
    }
}
