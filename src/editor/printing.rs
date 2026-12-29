use eframe::egui::*;
use std::{
    io::Write,
    process::{Command, Stdio},
};
use unicode_width::UnicodeWidthChar;
fn pages(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for line in text.split('\n') {
        let mut row = String::new();
        let mut col = 0;
        for c in line.chars() {
            if c.is_control() && c != '\t' {
                continue;
            }
            let n = if c == '\t' {
                4 - col % 4
            } else {
                c.width().unwrap_or(0)
            };
            if col + n > 80 {
                lines.push(row);
                row = String::new();
                col = 0
            }
            if c == '\t' {
                row.push_str(&" ".repeat(n))
            } else {
                row.push(c)
            }
            col += n
        }
        lines.push(row)
    }
    lines.chunks(55).map(|chunk| chunk.join("\n")).collect()
}
fn powershell() -> Command {
    let exe = if cfg!(windows) {
        "powershell.exe"
    } else {
        "/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe"
    };
    let mut cmd = Command::new(exe);
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-WindowStyle",
        "Hidden",
        "-Command",
    ]);
    cmd
}
#[derive(Default)]
pub struct Printing {
    pages: Vec<String>,
    page: usize,
    zoom: f32,
    setup: bool,
    printers: Vec<String>,
    windows: bool,
    printer: usize,
    first: usize,
    last: usize,
    copies: usize,
}
impl Printing {
    pub fn new(text: &str, setup: bool) -> Self {
        let pages = pages(text);
        let mut printers: Vec<String> = Command::new("lpstat")
            .arg("-a")
            .output()
            .ok()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .filter_map(|l| l.split_whitespace().next().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let windows = printers.is_empty();
        if windows&&let Ok(out)=powershell().arg("[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); Add-Type -AssemblyName System.Drawing; [Drawing.Printing.PrinterSettings]::InstalledPrinters").output()&&out.status.success(){
 printers=String::from_utf8_lossy(&out.stdout).lines().filter(|p|!p.trim().is_empty()).map(str::to_owned).collect();
 }
        Self {
            windows,
            last: pages.len(),
            pages,
            setup,
            printers,
            first: 1,
            copies: 1,
            zoom: 1.,
            ..Self::default()
        }
    }
    fn submit(&self) -> std::io::Result<String> {
        let mut cmd = if self.windows {
            let mut cmd = powershell();
            cmd.arg(include_str!("windows_print.ps1"));
            cmd
        } else {
            let mut cmd = Command::new("lp");
            cmd.args([
                "-d",
                &self.printers[self.printer],
                "-n",
                &self.copies.to_string(),
                "-t",
                "OpenViVi",
            ]);
            cmd
        };
        let mut child = cmd
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut pipe = child.stdin.take().unwrap();
        if self.windows {
            writeln!(pipe, "{}\n{}", self.printers[self.printer], self.copies)?;
        }
        let sent = pipe.write_all(
            self.pages[self.first - 1..self.last]
                .join("\x0c")
                .as_bytes(),
        );
        drop(pipe);
        let result = child.wait_with_output()?;
        sent?;
        if !result.status.success() {
            return Err(std::io::Error::other(String::from_utf8_lossy(
                &result.stderr,
            )));
        }
        Ok(String::from_utf8_lossy(&result.stdout).into_owned())
    }
    pub fn show(&mut self, ctx: &Context, msg: &mut String) -> bool {
        let mut done = false;
        let preview = Window::new("印刷・プレビュー")
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .collapsible(false);
        preview.show(ctx,|ui|{
 if self.setup{
 if self.printers.is_empty(){ui.label("印刷先がありません。Windows または CUPS のプリンター設定を確認してください。");}
 else{
 ComboBox::from_label("プリンター").selected_text(&self.printers[self.printer]).show_ui(ui,|ui|{for (i,p) in self.printers.iter().enumerate(){ui.selectable_value(&mut self.printer,i,p);}});
 ui.horizontal(|ui|{
 ui.label("ページ");ui.add(DragValue::new(&mut self.first).range(1..=self.last));ui.label("～");ui.add(DragValue::new(&mut self.last).range(self.first..=self.pages.len()));
 ui.label("部数");ui.add(DragValue::new(&mut self.copies).range(1..=99));});
 if ui.button("印刷を確定").clicked(){match self.submit(){Ok(s)=>{*msg=format!("印刷受付 {s}");done=true},Err(e)=>*msg=e.to_string()}}
 }
 if ui.button("プレビュー").clicked(){self.setup=false}
 }else{
 ui.horizontal(|ui|{
 if ui.button("前").clicked(){self.page=self.page.saturating_sub(1)}
 ui.label(format!("{} / {}",self.page+1,self.pages.len()));
 if ui.button("次").clicked(){self.page=(self.page+1).min(self.pages.len()-1)}
 ui.add(Slider::new(&mut self.zoom,0.5..=2.0));
 if ui.button("印刷…").clicked(){self.setup=true}
 });
 ScrollArea::both().max_height(ctx.screen_rect().height()*0.6).show(ui,|ui|{
 Frame::NONE.fill(Color32::WHITE).inner_margin(12).show(ui,|ui|{
 ui.add(Label::new(RichText::new(&self.pages[self.page]).monospace().size(crate::appearance::code_size(ctx)*self.zoom)).extend());
 });
 });
 }
 ui.label(msg.as_str());done=ui.button("閉じる").clicked()||done;
 });
        done
    }
}
#[test]
fn page_width_and_height() {
    assert_eq!(pages(&"日".repeat(41))[0].lines().count(), 2);
    assert_eq!(pages(&"\n".repeat(55)).len(), 2);
}
