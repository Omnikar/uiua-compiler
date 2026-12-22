use tamago::{Block, EncodingPrefix, Expr, Statement, Type, UnaryOp};

use crate::codegen::{
    CompileContext, ExceptionContext,
    utils::{assign, call_stmt, ident, malloc},
};

pub enum ExceptionKind {
    IndexOob { index: Expr, len: Expr },
}

pub struct Exception {
    source_file: String,
    line: u64,
    col: u64,
    kind: ExceptionKind,
}

impl ExceptionKind {
    pub fn at(self, span: &uiua::Span) -> Exception {
        let (line, col, source_file) = span.clone().code().map_or_else(
            || (0, 0, "<unknown>".to_owned()),
            |span| {
                (
                    u64::from(span.start.line),
                    u64::from(span.start.col),
                    match span.src {
                        uiua::InputSrc::File(path) => path.to_string_lossy().into_owned(),
                        uiua::InputSrc::Str(_) => "<stdin>".to_owned(),
                        _ => "<internal>".to_owned(),
                    },
                )
            },
        );
        Exception {
            source_file,
            line,
            col,
            kind: self,
        }
    }
}

impl From<Exception> for Expr {
    fn from(value: Exception) -> Expr {
        let (kind, data_field, data_fields, data_content) = match value.kind {
            ExceptionKind::IndexOob { index, len } => {
                ("INDEX_OOB", "index_oob", ["index", "len"], [index, len])
            }
        };
        Expr::new_init_struct_designated(
            ["kind", "source_file", "line", "col", "data"]
                .map(str::to_owned)
                .to_vec(),
            [
                ident(kind),
                Expr::new_str_lit(EncodingPrefix::None, &value.source_file),
                Expr::UInt(value.line),
                Expr::UInt(value.col),
                Expr::new_init_struct_designated(
                    vec![data_field.to_owned()],
                    vec![Expr::new_init_struct_designated(
                        data_fields.map(str::to_owned).to_vec(),
                        data_content.to_vec(),
                    )],
                ),
            ]
            .to_vec(),
        )
    }
}

impl Exception {
    pub fn expr(self) -> Expr {
        Expr::from(self)
    }

    pub(super) fn block(
        self,
        return_status_expr: Expr,
        ctx: &mut CompileContext,
        ex_ctx: ExceptionContext,
    ) -> Block {
        let exception_type = Type::raw("struct uiua_exception");
        let mut block = Block::new()
            .statement(assign(
                return_status_expr.clone(),
                malloc(Expr::new_sizeof(exception_type.clone())),
            ))
            .statement(assign(
                Expr::new_unary(return_status_expr, UnaryOp::Deref),
                Expr::new_cast(exception_type, self.expr()),
            ))
            .build();
        for (name, (info, n)) in ex_ctx.owned_vals {
            if let Some(destr) = ctx.tmk(info).destructor {
                block
                    .stmts
                    .push(call_stmt(destr, [ident(name), Expr::UInt(*n)]));
            }
        }
        block
            .stmts
            .push(Statement::GoTo(ex_ctx.exception_label.to_owned()));
        block
    }
}
