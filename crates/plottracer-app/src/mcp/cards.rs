//! The cards' own actions (`card` in `Workspace.tsx`), each through what its button calls, answered with what the card
//! or the bottom bar then says. A change is one undo step, as a press is.

use crate::app::PlotTracerApp;
use crate::calibration_card::AUTO_AXES_GREYED;
use crate::extraction::RunKind;
use crate::mcp::facts::area;
use crate::mcp::reply::{refuse, settled, text, when, Stage};
use crate::mcp::state::{box_text, counted, num, r1, Region};
use crate::overlays::Px;
use plottracer_engine::axes_type_configs::all_axes_type_configs;
use plottracer_engine::image_edit::CropRect;
use plottracer_engine::tool_mode::ToolMode;

pub enum Card {
    Capture(Option<Region>),
    GraphType(String),
    DataArea(Region),
    DetectAxes,
    Calibrate,
    DetectLegend,
    MarkLegend(Region),
    /// Its box, and the values of its circles from the smallest, where they were given.
    MarkSizeKey(Region, Vec<f64>),
    AutoExtract,
    Check,
    ColorTrace { color: String, scattered: bool },
    Erase(Region),
    UseCategoryNames,
}

fn label_of(id: &str) -> String {
    all_axes_type_configs().iter().find(|c| c.id == id).map_or_else(|| id.to_string(), |c| c.label.to_string())
}

fn legend_is(what: &str) -> String {
    format!("The legend is {what}, laid over the figure; every reader leaves it out, and auto_extract reads its entries.")
}

/// Detection fixed nothing: the card's words, the rectangle it still marked, and what is left to do.
fn nothing_detected(says: &str, marked: Option<Region>) -> String {
    let area = marked.map(|a| format!(" The data area is still marked: {}.", box_text(&a))).unwrap_or_default();
    let next = if says.contains("Horizontal bars") {
        " No tool ticks Horizontal bars: ask the user to do it, then run detect_axes again."
    } else {
        " No tool places a calibration point: ask the user to calibrate the figure by hand, then call get_state."
    };
    format!("The card says: \"{says}\"{area}{next}")
}

impl PlotTracerApp {
    /// Start a reader once none is at work, and go on when it has ended and the screen shows it. The step is recorded
    /// by what the reader itself wrote, so that a change of the person's meanwhile is never taken for the agent's.
    fn agent_run(&mut self, begin: impl FnOnce(&mut PlotTracerApp) + 'static, kind: RunKind, label: String, then: impl FnOnce(&mut PlotTracerApp, bool) -> Stage + 'static) -> Stage {
        when(
            |app| !app.w.extraction.busy(),
            move |app, _| {
                begin(app);
                app.w.extraction.applied = None;
                app.w.ask_run(kind);
                when(
                    |app| !app.w.extraction.busy(),
                    move |app, _| {
                        let applied = app.w.extraction.applied.take();
                        if let Some(stamp) = applied {
                            app.agent_step_at(stamp, label);
                        }
                        let tip = app.w.calib.refusal.clone();
                        settled(move |app, _| {
                            app.agents.tip = tip;
                            then(app, applied.is_some())
                        })
                    },
                )
            },
        )
    }

    /// What was raised while the action ran, as the bottom bar says it.
    fn said_or(&mut self, otherwise: &str) -> Stage {
        refuse(self.agents.tip.take().unwrap_or_else(|| otherwise.into())).into()
    }

    pub(crate) fn agent_card(&mut self, card: Card) -> Stage {
        let before = self.w.stamp();
        match card {
            Card::Capture(r) => {
                let (w, h) = self.w.image.as_ref().map_or((0.0, 0.0), |i| (i.width as f64, i.height as f64));
                let r = r.unwrap_or(Region { x: 0.0, y: 0.0, width: w, height: h });
                if let Err(why) = self.w.capture_rect(&CropRect { x: r.x, y: r.y, width: r.width, height: r.height }) {
                    return refuse(why).into();
                }
                settled(|app, _| {
                    let size = app.w.image.as_ref().map(|i| format!(" ({} \u{d7} {} pixels)", i.width, i.height)).unwrap_or_default();
                    text(format!("Captured the figure{size}, as Capture figure does. PlotTracer suggests a graph type in a moment (get_state). Next: set_graph_type, then detect_axes.")).into()
                })
            }
            Card::GraphType(id) => {
                // picked is picked, also the type already in use: a suggestion still to come must not switch it
                self.w.suggestion.picked_by_hand();
                if id != self.w.config_id {
                    self.w.change_type(&id);
                }
                let label = label_of(&id);
                self.agent_step_if_changed(before, format!("Picked the graph type {label}"));
                settled(move |app, _| {
                    let other = app.w.suggestion.shown.as_deref().filter(|s| *s != id).map(|s| format!(" (PlotTracer suggested {})", label_of(s))).unwrap_or_default();
                    text(format!("The graph type is {label}{other}. Next: detect_axes.")).into()
                })
            }
            Card::DataArea(r) => {
                self.w.mark_data_area(r.x, r.y, r.width, r.height);
                if self.w.stamp() == before {
                    return refuse("PlotTracer did not take that rectangle as the data area.").into();
                }
                self.agent_step("Marked the data area");
                text(format!("The data area is {}. The automatic tools search only inside it.", box_text(&r))).into()
            }
            Card::DetectAxes => self.agent_detect_axes(),
            Card::Calibrate => {
                self.w.set_mode(ToolMode::Calibrate);
                self.w.run_calibration();
                if !self.w.session.is_calibrated() {
                    let why = self.w.session.get_calibration_error().map(str::to_string);
                    return refuse(why.unwrap_or_else(|| "PlotTracer could not calibrate from these points; get_state shows them and what the card says.".into())).into();
                }
                self.w.calibrated_by_agent = Some(self.w.session.generation());
                self.agent_step_if_changed(before, "Pressed Calibrate");
                settled(|_, _| {
                    text("Calibrated, as the Calibrate button calibrates. No person has checked the calibration: get_state and the strip say so. Next: the legend (detect_legend), then auto_extract.").into()
                })
            }
            Card::DetectLegend => self.agent_run(|app| app.w.set_mode(ToolMode::Legend), RunKind::DetectLegend, "Detected the legend".into(), |app, did| {
                let legend = app.w.session.get_legend_region().map(crate::mcp::facts::region);
                if !did && legend.is_none() {
                    return app.said_or("No legend could be found on this figure.");
                }
                text(legend_is(&legend.map_or_else(|| "marked".into(), |r| box_text(&r)))).into()
            }),
            Card::MarkLegend(r) => {
                self.w.set_mode(ToolMode::Legend);
                self.w.mark_legend(area(r));
                self.agent_step("Marked the legend");
                text(legend_is(&box_text(&r))).into()
            }
            Card::MarkSizeKey(r, values) => {
                let b = area(r);
                self.agent_run(|app| app.w.set_mode(ToolMode::Legend), RunKind::ReadSizeKey([b.x, b.y, b.width, b.height]), "Marked the size key".into(), move |app, did| {
                    if !did {
                        return app.said_or("No circles were found in that box.");
                    }
                    let n = app.w.session.get_size_key().len();
                    if !values.is_empty() && values.len() != n {
                        return refuse(format!("The key has {n} circles, and {} values were given: one for each, from the smallest circle, or none.", values.len())).into();
                    }
                    for (i, v) in values.iter().enumerate() {
                        app.w.set_key_value(i, &plottracer_core::model::math_functions::js::number_to_string(*v));
                    }
                    let rows: Vec<String> = app.w.session.get_size_key().iter().map(|k| format!("  {:.1} px wide: {}", k.diameter, k.value.map_or("its number was not read".into(), plottracer_core::model::math_functions::js::number_to_string))).collect();
                    let more = if app.w.session.get_size_key().iter().all(|k| k.value.is_some()) { "" } else { "\nCall again with values, from the smallest circle, to give what was not read." };
                    text(format!("The size key, masked for every reader:\n{}{more}", rows.join("\n"))).into()
                })
            }
            Card::AutoExtract => self.agent_run(|app| app.w.set_mode(ToolMode::Extract), RunKind::AutoExtract, if self.w.is_heatmap() { "Auto-extracted all cells" } else if self.w.is_pie() { "Auto-extracted all slices" } else { "Auto-extracted all series" }.into(), |app, _| {
                let Some(said) = app.w.extraction.said.auto.clone() else { return app.said_or("Auto-extract read nothing.") };
                let places = match app.w.extraction.places.len() {
                    0 => String::new(),
                    n => format!("\nPlaces to check ({n}): get_state lists them."),
                };
                let check = app.w.extraction.said.check.clone().map(|t| format!("\n{t}")).unwrap_or_default();
                text(format!("{}{check}{places}", said.join("\n"))).into()
            }),
            Card::Check => self.agent_run(|app| app.w.set_mode(ToolMode::Extract), RunKind::Check, "Checked against the figure".into(), |app, _| {
                let Some(said) = app.w.extraction.said.check.clone() else { return app.said_or("Nothing was checked.") };
                let places: Vec<String> = app.w.extraction.places.iter().filter(|p| p.from == Some(crate::places::ListedBy::Check)).map(|p| format!("\n  - at ({}, {}): {}", num(p.at[0].round()), num(p.at[1].round()), app.w.place_text(p))).collect();
                text(format!("{said}{}", places.concat())).into()
            }),
            Card::ColorTrace { color, scattered } => {
                // the shape is this call's own: the card keeps what the person set
                let theirs = self.w.extraction.inputs.scattered;
                let begin = {
                    let color = color.clone();
                    move |app: &mut PlotTracerApp| {
                        app.w.pick_extraction_tool(ToolMode::ColorTrace);
                        app.w.type_color(color);
                        app.w.extraction.inputs.scattered = scattered;
                    }
                };
                self.agent_run(begin, RunKind::Trace, format!("Color-traced {color}"), move |app, did| {
                    app.w.extraction.inputs.scattered = theirs;
                    let said = app.w.extraction.said.info.clone().filter(|s| !s.is_empty()).or_else(|| app.agents.tip.take());
                    if did {
                        text(said.unwrap_or_else(|| format!("Traced {color}."))).into()
                    } else {
                        refuse(said.unwrap_or_else(|| format!("Nothing of {color} was found inside the data area."))).into()
                    }
                })
            }
            Card::Erase(r) => {
                let mut erased = 0;
                self.w.keeping_selection(|w| erased = w.session.erase_in_rect(area(r)));
                if erased == 0 {
                    return refuse("Nothing was inside that rectangle, so nothing was erased.").into();
                }
                self.w.commit();
                self.agent_step("Erased a rectangle");
                text(format!("Erased {} inside {}, in every series.", counted(erased, "point", "points"), box_text(&r))).into()
            }
            Card::UseCategoryNames => {
                let Some(offer) = self.w.calib.name_offer.clone().filter(|o| !o.names.is_empty()) else {
                    return refuse("No category names are offered. They are read from the labels after detect_axes, once the user has pressed Calibrate.").into();
                };
                self.w.use_names(&offer);
                self.agent_step_if_changed(before, "Used the category names");
                let names: Vec<String> = offer.names.iter().map(|n| format!("\"{}\"", n.text)).collect();
                settled(move |_, _| text(format!("The categories are named {}, as Use them names them.", names.join(", "))).into())
            }
        }
    }

    fn agent_detect_axes(&mut self) -> Stage {
        if !self.w.auto_axes_apply() {
            return refuse(format!("{AUTO_AXES_GREYED} Ask the user to calibrate it.")).into();
        }
        when(
            |app| !app.auto_axes.busy(),
            |app, ctx| {
                app.w.set_mode(ToolMode::Calibrate);
                app.w.calib_expanded = true;
                app.w.calib.refusal = None;
                let before = app.w.stamp();
                app.w.second_axis = false;
                app.detect_axes(ctx);
                when(
                    |app| !app.auto_axes.busy(),
                    move |app, _| {
                        app.agent_step_if_changed(before, "Ran Automatic axis detection");
                        let did = app.w.stamp() != before;
                        let says = app.w.calib.refusal.clone();
                        settled(move |app, _| app.agent_axes_answer(did, says))
                    },
                )
            },
        )
    }

    fn agent_axes_answer(&mut self, did: bool, says: Option<String>) -> Stage {
        let s = &self.w.session;
        let placed = s.get_placed_points();
        let mut points = Vec::new();
        let mut missing = Vec::new();
        for st in s.get_steps() {
            let Some(p) = placed.get(&st.key) else {
                missing.push(st.label);
                continue;
            };
            let values: Vec<&str> = p.values.iter().map(String::as_str).filter(|v| !v.is_empty()).collect();
            let values = if p.values.is_empty() { String::new() } else { format!(" = {}", values.join(", ")) };
            points.push(format!("{} at pixel ({}, {}){values}", st.label, r1(p.px), r1(p.py)));
        }
        let marked = s.get_data_area().map(crate::mcp::facts::region);
        if let Some(says) = says.as_ref().filter(|_| points.is_empty()) {
            return refuse(nothing_detected(says, marked)).into();
        }
        self.agent_waits_for_calibration();
        let mut t = format!("Automatic axis detection {}: {}.", if did { "placed" } else { "left" }, if points.is_empty() { "no points".into() } else { points.join("; ") });
        if let Some(a) = marked {
            t += &format!(" The data area is {}.", box_text(&a));
        }
        if self.w.second_axis {
            t += " There is a second Y axis at the right: its series go in a graph of their own. Once this one is calibrated, add_graph with own_values and detect_axes again read it.";
        }
        if let Some(says) = says {
            t += &format!(" The card says: \"{says}\"");
        }
        t += &if missing.is_empty() {
            " The user now checks these points and presses Calibrate; until then the tools that change data are refused. Call get_state to see when it is calibrated.".to_string()
        } else {
            let them = if missing.len() == 1 { "it" } else { "them" };
            format!(
                " Not placed: {}. Detection could not fix {them}, and no tool places a calibration point: ask the user to place {them} and press Calibrate. Call get_state to see when it is calibrated.",
                missing.join(", ")
            )
        };
        text(t).into()
    }

    /// Fill a region into the active series, as a click with the tool does.
    pub(crate) fn agent_fill(&mut self, at: Px) -> Result<String, String> {
        self.w.set_mode(ToolMode::SegmentFill);
        let added = self.w.fill_points(at.0, at.1)?;
        if added == 0 {
            return Err("Fill a region added nothing to this series.".into());
        }
        self.w.commit();
        self.agent_step("Filled a region");
        Ok(format!("Filled the region at pixel ({}, {}): {}, read as a curve.", num(at.0), num(at.1), counted(added, "point", "points")))
    }
}
