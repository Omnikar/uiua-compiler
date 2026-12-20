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
    pub fn add_node(
        &mut self,
        label: String,
        id: impl Into<Rc<str>>,
        num_ins: usize,
        num_outs: usize,
    ) -> Rc<str> {
        let id = id.into();
        if self.nodes.contains_key(&*id) {
            self.add_node(label, format!("{id}0"), num_ins, num_outs)
        } else {
            self.nodes.insert(
                id.clone(),
                Node {
                    label,
                    id: id.clone(),
                    num_ins,
                    num_outs,
                },
            );
            id
        }
    }
    pub fn add_edge(
        &mut self,
        from: impl Into<Rc<str>>,
        to: impl Into<Rc<str>>,
        from_offset: usize,
        to_offset: usize,
    ) {
        let (from, to) = (from.into(), to.into());
        // let to_node = self.nodes.get_mut(&to).unwrap();
        // to_node.num_ins = to_node.num_ins.max(to_offset + 1);
        // let from_node = self.nodes.get_mut(&from).unwrap();
        // from_node.num_outs = from_node.num_outs.max(from_offset + 1);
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
    num_ins: usize,
    num_outs: usize,
    id: Rc<str>,
}
impl Node {
    fn dot_str(&self) -> String {
        let mut top_cells = Vec::new();
        let mut bottom_cells = Vec::new();
        let ins = self.num_ins.max(1);
        let outs = self.num_outs.max(1);
        let lcm = Node::lcm(ins, outs);
        let in_span = lcm / ins;
        let out_span = lcm / outs;
        if !self.label.is_empty() {
            for i in 0..outs {
                top_cells.push(format!(
                    r#"<TD PORT="t{i}" COLSPAN="{out_span}" WIDTH="5"></TD>"#
                ));
            }
            for i in 0..ins {
                bottom_cells.push(format!(
                    r#"<TD PORT="b{i}" COLSPAN="{in_span}" WIDTH="5"></TD>"#
                ));
            }
        }
        let label_str = if self.label.is_empty() && (self.num_ins * self.num_outs == 0) {
            let mut cells = Vec::new();
            for i in 0..(self.num_ins.max(self.num_outs)) {
                cells.push(format!(
                    r#"<TD PORT="{}{}" CELLPADDING="5"></TD>"#,
                    if self.num_ins == 0 { "t" } else { "b" },
                    i
                ));
            }
            format!(r"<TR>{}</TR>", cells.join(""))
        } else {
            format!(
                r#"<TR><TD COLSPAN="{lcm}">{}</TD></TR>"#,
                self.label.replace('\n', "<BR/>")
            )
        };
        let top_str = format!(
            r#"<TR><TD ROWSPAN="3"></TD>{}<TD ROWSPAN="3"></TD></TR>"#,
            top_cells.join("")
        );
        let bottom_str = format!(r"<TR>{}</TR>", bottom_cells.join(""));
        format!(
            r#"
s{} [label=<
    <TABLE BORDER="0" CELLBORDER="{}" CELLSPACING="0">
      {}
      {}
      {}
    </TABLE>>
    fontcolor="{}"
];
"#,
            self.id,
            u8::from(self.label.is_empty()),
            if self.label.is_empty() {
                String::new()
            } else {
                top_str
            },
            label_str,
            if self.label.is_empty() {
                String::new()
            } else {
                bottom_str
            },
            self.color()
        )
    }
    fn color(&self) -> String {
        "#".to_owned()
            + match self.num_ins {
                0 => "ed5e6a",
                1 => "95d16a",
                2 => "54b0fc",
                3 => "8078f1",
                4 => "f590c8",
                5 => "f870a0",
                _ => "ff5080",
            }
    }
    fn lcm(a: usize, b: usize) -> usize {
        fn gcd(a: usize, b: usize) -> usize {
            let mut a = a;
            let mut b = b;
            while b != 0 {
                (a, b) = (b, a % b);
            }
            a
        }
        (a * b) / gcd(a, b)
    }
}

struct Edge {
    from: Rc<str>,
    to: Rc<str>,
    from_offset: usize,
    to_offset: usize,
}
impl Edge {
    fn dot_str(&self) -> String {
        format!(
            "s{}:t{} -> s{}:b{};",
            self.from, self.from_offset, self.to, self.to_offset
        )
    }
}
