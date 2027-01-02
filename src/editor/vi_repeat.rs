use super::tabs::NormalChange;
use super::*;

impl Editor {
    pub(super) fn normal_repeat(&mut self, ctx: &Context, count: Option<usize>) -> bool {
        let Some(change) = self.tabs[self.active].last_change.clone() else {
            self.error = "繰り返す変更がありません".into();
            return true;
        };
        match change {
            NormalChange::Delete { count: previous } => {
                self.normal_delete(ctx, count.unwrap_or(previous))
            }
            NormalChange::Put {
                before,
                count: previous,
                register,
            } => self.normal_put_with_register(ctx, before, count.unwrap_or(previous), register),
            NormalChange::Operator {
                kind,
                motion,
                count: previous,
                inserted,
            } => self.normal_operator_apply(
                ctx,
                kind,
                motion,
                count.unwrap_or(previous),
                (kind == super::vi::OperatorKind::Change).then_some(inserted.as_str()),
            ),
        }
    }
}
