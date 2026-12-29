use tamago::{BaseType, Block, EncodingPrefix, Expr, IfBuilder, Statement, Type, UnaryOp};

use crate::codegen::{
    CompileContext, ExceptionContext,
    utils::{assign, call, call_stmt, cast, ident, malloc, sizeof, var},
};

pub enum ExceptionKind {
    IndexOob {
        index: Expr,
        len: Expr,
    },
    ShapeMismatch {
        axis_i: Expr,
        lhs_len: Expr,
        rhs_len: Expr,
    },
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
            ExceptionKind::IndexOob { index, len } => (
                "INDEX_OOB",
                "index_oob",
                vec!["index", "len"],
                vec![index, len],
            ),
            ExceptionKind::ShapeMismatch {
                axis_i,
                lhs_len,
                rhs_len,
            } => (
                "SHAPE_MISMATCH",
                "shape_mismatch",
                vec!["axis_i", "lhs_len", "rhs_len"],
                vec![axis_i, lhs_len, rhs_len],
            ),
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
                        data_fields.into_iter().map(str::to_owned).collect(),
                        data_content,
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
                malloc(sizeof(exception_type.clone())),
            ))
            .statement(assign(
                Expr::new_unary(return_status_expr, UnaryOp::Deref),
                cast(exception_type, self.expr()),
            ))
            .build();
        ctx.with_block(&mut block).invk_destrs(ex_ctx.owned_vals);
        block
            .stmts
            .push(Statement::GoTo(ex_ctx.exception_label.to_owned()));
        block
    }
}

pub fn exception_handler(return_status_expr: Expr) -> IfBuilder {
    let mut block = Block::new().build();
    let error_msg = var(
        "error_msg",
        Type::ptr(Type::base(BaseType::Char)),
        Some(call("fmt_exception", [return_status_expr.clone()])),
        &mut block,
    );
    block.stmts.push(call_stmt(
        "fprintf",
        [
            ident("stderr"),
            Expr::new_str_lit(EncodingPrefix::None, "%s\n"),
            error_msg.clone(),
        ],
    ));
    block.stmts.push(call_stmt("free", [error_msg]));
    IfBuilder::new_with_then(return_status_expr, block)
}
