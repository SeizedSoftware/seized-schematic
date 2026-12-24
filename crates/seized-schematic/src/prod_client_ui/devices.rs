//! What the workshop's devices are sent (BLD-039, BLD-048): labels to the workplace's label
//! printer or a printer of the system, wires to a wire-fabrication machine, each to the
//! address the administrator gave the device.

use std::io::Write as _;
use std::net::{TcpStream, ToSocketAddrs as _};
use std::time::Duration;

use eframe::egui;
use seized_core::prod_devices::{self as pd, Address, Device, Interface};
use seized_core::prod_order::Order;
use seized_geom::pt;
use seized_io::pdf::{self, Mark};

use super::{Done, ProductionClient};
use crate::output_ui::OutputResources;
use crate::spool::DriverChoices;
use crate::state::AppState;

/// How long a device in the network may take to answer.
const PATIENCE: Duration = Duration::from_secs(5);

/// A printer labels can go to.
#[derive(Debug, Clone, PartialEq)]
pub enum LabelPrinter {
    /// A device of the workplace: its software lays the labels out.
    Device(Device),
    /// A printer of the system, by name: the labels are drawn here, a page each.
    System(String),
}

impl LabelPrinter {
    fn name(&self) -> &str {
        match self {
            LabelPrinter::Device(d) => &d.name,
            LabelPrinter::System(n) => n,
        }
    }
}

/// The label printing dialog (BLD-039).
#[derive(Debug, Clone, PartialEq)]
pub struct PrintDialog {
    /// The items of the current step labels are printed for.
    pub items: Vec<usize>,
    pub printers: Vec<LabelPrinter>,
    pub printer: Option<LabelPrinter>,
    /// The labels to print, `1-3, 7`; empty prints all.
    pub range: String,
    pub copies: u16,
    pub error: Option<String>,
}

/// Gives `content` to device `d`: over the network, or as a file named after `name` in the
/// folder its software watches.
pub fn deliver(d: &Device, name: &str, content: &[u8]) -> Result<(), String> {
    match d.address()? {
        Address::Network(at) => {
            let fail = |e: std::io::Error| format!("{} ({at}): {e}", d.name);
            let mut last = None;
            for to in at.to_socket_addrs().map_err(fail)? {
                match TcpStream::connect_timeout(&to, PATIENCE) {
                    Ok(mut s) => {
                        s.set_write_timeout(Some(PATIENCE)).map_err(fail)?;
                        s.write_all(content).map_err(fail)?;
                        return s.shutdown(std::net::Shutdown::Write).map_err(fail);
                    }
                    Err(e) => last = Some(e),
                }
            }
            Err(last.map_or_else(|| format!("{}: {at} is not known", d.name), fail))
        }
        Address::Folder(dir) => {
            if !dir.is_dir() {
                return Err(format!("{}: there is no folder {}", d.name, dir.display()));
            }
            let safe: String = name
                .chars()
                .map(|c| if c.is_alphanumeric() { c } else { '_' })
                .collect();
            // Written beside and renamed: the software never sees half a file.
            let id = uuid::Uuid::new_v4().simple();
            let part = dir.join(format!("{safe}-{id}.part"));
            let file = part.with_extension("csv");
            std::fs::write(&part, content)
                .and_then(|()| std::fs::rename(&part, &file))
                .map_err(|e| format!("{}: {e}", file.display()))
        }
    }
}

impl ProductionClient {
    /// The devices of the signed-in workplace for `interface`.
    fn devices(&self, interface: Interface) -> impl Iterator<Item = &Device> {
        self.workplace
            .iter()
            .flat_map(|w| &w.devices)
            .filter(move |d| d.interface == interface)
    }

    /// Whether something for `interface` is at hand. A workshop without workplaces prints on
    /// the printers of the system.
    pub(super) fn has_device(&self, interface: Interface) -> bool {
        self.devices(interface).next().is_some()
            || (interface == Interface::Printer && !self.workflow.workplaces)
    }
}

impl AppState {
    /// The label printing dialog for items `items` of the current step (BLD-039), the workplace's own
    /// printer chosen.
    pub fn production_print_dialog(&self, items: Vec<usize>) -> PrintDialog {
        let printers: Vec<LabelPrinter> = self
            .production_client
            .iter()
            .flat_map(|p| p.devices(Interface::Printer))
            .cloned()
            .map(LabelPrinter::Device)
            .chain(
                self.spooler
                    .printers()
                    .into_iter()
                    .map(|p| LabelPrinter::System(p.name)),
            )
            .collect();
        PrintDialog {
            items,
            printer: printers.first().cloned(),
            printers,
            range: String::new(),
            copies: 1,
            error: None,
        }
    }

    /// The label data of items `indexes` of the current step (BLD-039), a connection's fields
    /// joined by the chosen separator.
    pub fn production_label_data(&self, indexes: &[usize]) -> Result<String, String> {
        let v = self.production.as_ref().ok_or("Open an order")?;
        let labels = self
            .production_client
            .as_ref()
            .map(|p| p.user.labels.clone())
            .unwrap_or_default();
        let step = v.step.ok_or("Open a work step")?;
        pd::label_data(&v.order, step, indexes, &labels)
    }

    /// Prints what dialog `d` says; how many labels.
    pub fn production_print(&mut self, d: &PrintDialog) -> Result<usize, String> {
        let printer = d.printer.as_ref().ok_or("Choose a printer")?;
        let chosen: Vec<usize> = pd::label_range(&d.range, d.items.len())?
            .into_iter()
            .map(|k| d.items[k])
            .collect();
        let data = self.production_label_data(&chosen)?;
        let copies = d.copies.max(1);
        match printer {
            LabelPrinter::Device(device) => {
                let name = self
                    .production
                    .as_ref()
                    .map(|v| v.order.name.clone())
                    .unwrap_or_default();
                deliver(device, &name, data.repeat(copies.into()).as_bytes())?;
            }
            LabelPrinter::System(name) => {
                let file = std::env::temp_dir()
                    .join(format!("seized-labels-{}.pdf", uuid::Uuid::new_v4()));
                let sheet = self.label_sheets(&data)?;
                std::fs::write(&file, sheet).map_err(|e| format!("{}: {e}", file.display()))?;
                let sent =
                    self.spooler
                        .print(name, &file, copies.into(), true, &DriverChoices::default());
                // The spooler has its own copy by now.
                let _ = std::fs::remove_file(&file);
                sent?;
            }
        }
        Ok(chosen.len() * usize::from(copies))
    }

    /// A PDF with a page of the label's size for each line of `data`, in the user's font.
    fn label_sheets(&mut self, data: &str) -> Result<Vec<u8>, String> {
        let l = self
            .production_client
            .as_ref()
            .map(|p| p.user.labels.clone())
            .unwrap_or_default();
        let (width, height) = l.label;
        let pages: Vec<Vec<Mark>> = data
            .lines()
            .map(|line| {
                vec![Mark::Text {
                    at: pt(width / 2.0, height / 2.0),
                    em: l.letters,
                    text: line.replace('\t', "    "),
                    font: Some(l.font.clone()).filter(|f| !f.is_empty()),
                }]
            })
            .collect();
        let dir = std::env::temp_dir();
        let vars = self.project_path_vars();
        pdf::sheets(
            l.label,
            &pages,
            &mut OutputResources {
                fonts: &mut self.fonts,
                vars,
                project: &dir,
                out_dir: &dir,
                copy_linked: false,
                copied: Default::default(),
                progress: self.progress.clone(),
            },
        )
    }

    /// The machines the open order's wires can go to: those of the workplace.
    pub fn production_machines(&self) -> Vec<Device> {
        self.production_client
            .iter()
            .flat_map(|p| p.devices(Interface::WireFabrication))
            .cloned()
            .collect()
    }

    /// Sends the wires of connections `items` (all without any) of the open order to machine
    /// `d` (BLD-048).
    pub fn production_send_wires(&self, d: &Device, items: Option<&[usize]>) -> Result<(), String> {
        let v = self.production.as_ref().ok_or("Open an order")?;
        send_wires(d, &v.order, items)
    }
}

/// Sends the wires of connections `items` of order `o`, all without any, to machine `d`.
pub fn send_wires(d: &Device, o: &Order, items: Option<&[usize]>) -> Result<(), String> {
    let all: Vec<usize>;
    let items = match items {
        Some(i) => i,
        None => {
            all = (0..o.data.connections.len()).collect();
            &all
        }
    };
    deliver(d, &o.name, pd::machine_data(o, items)?.as_bytes())
}

/// The label printing dialog (BLD-039).
pub(super) fn print_dialog(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state
        .production_client
        .as_mut()
        .and_then(|p| p.print.take())
    else {
        return;
    };
    let i = state.i18n.clone();
    let mut answer = None;
    egui::Window::new(i.tr("Print labels"))
        .id(egui::Id::unique("production_print_labels"))
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .collapsible(false)
        .show(ctx, |ui| {
            egui::Grid::new("production_print")
                .num_columns(2)
                .show(ui, |ui| {
                    let l = ui.label(i.tr("Printer"));
                    egui::ComboBox::from_id_salt("production_printer")
                        .selected_text(d.printer.as_ref().map_or("-", LabelPrinter::name))
                        .show_ui(ui, |ui| {
                            for p in &d.printers {
                                ui.selectable_value(&mut d.printer, Some(p.clone()), p.name());
                            }
                        })
                        .response
                        .labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("Labels"));
                    ui.add(egui::TextEdit::singleline(&mut d.range).hint_text(format!(
                        "{} (1-{})",
                        i.tr("All"),
                        d.items.len()
                    )))
                    .labelled_by(l.id)
                    .on_hover_text(i.tr("Numbers and ranges, as in 1-3, 7; empty prints all"));
                    ui.end_row();
                    let l = ui.label(i.tr("Copies"));
                    ui.add(egui::DragValue::new(&mut d.copies).range(1..=99))
                        .labelled_by(l.id);
                    ui.end_row();
                });
            match state.production_label_data(&d.items) {
                Ok(text) => {
                    egui::ScrollArea::vertical()
                        .max_height(120.0)
                        .show(ui, |ui| ui.monospace(&text));
                    if ui
                        .button(i.tr("Copy label data"))
                        .on_hover_text(i.tr("For a label program without an address"))
                        .clicked()
                    {
                        ui.ctx().copy_text(text);
                    }
                }
                Err(e) => d.error = Some(e),
            }
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            answer = crate::app::ok_cancel(ui, &i, i.tr("Print"));
        });
    match answer {
        Some(true) => match state.production_print(&d) {
            Ok(n) => {
                if let Some(p) = state.production_client.as_mut() {
                    p.message = Some(format!("{}: {n}", i.tr("Labels sent to the printer")));
                }
                return;
            }
            Err(e) => d.error = Some(e),
        },
        Some(false) => return,
        None => {}
    }
    if let Some(p) = state.production_client.as_mut() {
        p.print = Some(d);
    }
}

/// The button for the wire-fabrication machine (BLD-048): the wires go there, its file with
/// the holders comes back.
pub(super) fn machine_menu(
    state: &mut AppState,
    ui: &mut egui::Ui,
    label: &str,
    index: usize,
    result: &mut Done,
) {
    let i = state.i18n.clone();
    ui.menu_button(label, |ui| {
        let machines = state.production_machines();
        if machines.is_empty() {
            ui.label(i.tr("This workplace has no wire-fabrication machine"));
        }
        let marked: Vec<usize> = state
            .production_targets(index)
            .map(|t| t.iter().map(|r| r.index).collect())
            .unwrap_or_default();
        for d in &machines {
            for (label, items) in [
                ("Send the marked wires", Some(&marked)),
                ("Send all wires", None),
            ] {
                let text = format!("{}: {}", i.tr(label), d.name);
                if ui.button(text).clicked() {
                    *result = state.production_send_wires(d, items.map(Vec::as_slice));
                    if result.is_ok() {
                        super::work::say(state, "The wires were sent to the machine");
                    }
                }
            }
        }
        if ui.button(i.tr("Read the machine's file…")).clicked() {
            *result = super::work::read_holders(state);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read as _;

    fn device(address: String) -> Device {
        Device {
            interface: Interface::Printer,
            name: "Labels".into(),
            address,
        }
    }

    #[test]
    fn data_goes_to_a_folder_or_over_the_network() {
        // BLD-039, BLD-048: the device's address.
        let tmp = tempfile::tempdir().unwrap();
        let folder = device(tmp.path().display().to_string());
        deliver(&folder, "Cabinet 1/2", b"a;b\n").unwrap();
        deliver(&folder, "Cabinet 1/2", b"a;b\n").unwrap();
        let files: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .map(|f| f.unwrap().path())
            .collect();
        assert_eq!(files.len(), 2, "one does not replace the other");
        assert!(files.iter().all(|f| f.extension().unwrap() == "csv"));
        assert_eq!(std::fs::read(&files[0]).unwrap(), b"a;b\n");
        assert!(deliver(&device("/no/such/folder".into()), "x", b"").is_err());

        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap().to_string();
        let got = std::thread::spawn(move || {
            let mut text = String::new();
            l.accept().unwrap().0.read_to_string(&mut text).unwrap();
            text
        });
        deliver(&device(at), "x", b"a;b\n").unwrap();
        assert_eq!(got.join().unwrap(), "a;b\n");
    }
}
