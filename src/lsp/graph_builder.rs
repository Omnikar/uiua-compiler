use itertools::Itertools;
use std::collections::HashMap;
use std::io::Write;
use std::process::Stdio;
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
                    id: id.clone(),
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
        self.nodes.get_mut(&from).unwrap().side_ports =
            self.nodes[&from].side_ports.max(from_offset.unsigned_abs());
        self.nodes.get_mut(&to).unwrap().side_ports =
            self.nodes[&to].side_ports.max(to_offset.unsigned_abs());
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
            r"
digraph structs {{
    rankdir=BT;
    node [shape=plaintext]
    {inner}
}}
"
        )
    }
    pub fn build(&self) -> Result<String, GraphGenError> {
        let mut dot = std::process::Command::new("dot")
            .arg("-Tsvg")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(GraphGenError::Run)?;
        if let Some(mut stdin) = dot.stdin.take() {
            stdin
                .write_all(self.dot_str().as_bytes())
                .map_err(GraphGenError::Write)?;
        }
        let output = dot.wait_with_output().map_err(GraphGenError::Wait)?;
        output
            .status
            .success()
            .then_some(String::from_utf8(output.stdout)?)
            .ok_or(GraphGenError::Status(output.status))
    }
}
struct Node {
    label: String,
    side_ports: usize,
    id: Rc<str>,
}
impl Node {
    fn dot_str(&self) -> String {
        let mut cells = Vec::new();
        for i in (1..=self.side_ports).rev() {
            cells.push(format!(r#"<TD PORT="f_{i}"></TD>"#));
        }
        cells.push(format!(r#"<TD PORT="f0">{}</TD>"#, self.label));
        for i in 1..=self.side_ports {
            cells.push(format!(r#"<TD PORT="f{i}"></TD>"#));
        }
        format!(
            r#"
s{} [label=<
    <TABLE BORDER="1" CELLBORDER="1" CELLSPACING="0">
      <TR>{}</TR>
    </TABLE>>
];
"#,
            self.id,
            cells.join("")
        )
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

#[derive(thiserror::Error, Debug)]
pub enum GraphGenError {
    #[error("Failed to run `dot`")]
    Run(#[source] std::io::Error),
    #[error("`dot` failed with status {0}")]
    Status(std::process::ExitStatus),
    #[error("Could not write to Stdin")]
    Write(#[source] std::io::Error),
    #[error("Could not wait for Stdout")]
    Wait(#[source] std::io::Error),
    #[error("`dot` returned invalid UTF8")]
    String(#[from] std::string::FromUtf8Error),
}
