# Code review of the Rust PlotTracer, 2026-12-23

Read at commit 2b54680, in parts by several reviewers. "Both" marks a fault today's app has too.

## Data can be lost, wrong, or changed without leave

- [x] **R1** Agents: a step waiting in `agents.queue` runs without approval after Disconnect (`mcp/bridge.rs:401`).
- [x] **R2** Heatmap cells are reread with the old calibration after rotate, flip or crop, and stay wrong (`image_edits.rs:71`).
- [x] **R3** Map from the bottom left: after an undo across a type change the picture height is 0, and Y is wrong (`workspace.rs:226`).
- [x] **R4** Exporting one series or figure marks the whole document as saved (`export_menu.rs:178`, `mcp/doing.rs:920`).
- [x] **R5** Closing the window while a file is being written loses that file (`documents.rs:649`).
- [x] **R6** A late graph type suggestion lands on another figure (`figures.rs:109`).

## Files: honest ones that go wrong

- [x] **F1** Both. A project of several figures whose project.json is over 32 MiB saves but does not open (`project_container.rs:484`).
- [x] **F2** Both. A WebPlotDigitizer project with several pictures opens every figure on the first (`wpd_import.rs`, `list_wpd_project`).
- [x] **F3** Both. Engauge figures in very small units are refused: absolute 1e-9 and 1e-12 (`dig_import.rs:1284`, `:1331`).
- [x] **F4** Both. A PDF whose first page fails is refused whole, without its reason (`paged.rs:99`, `:147`, `:164`).

## Files: small crafted ones that take the program down

- [x] **C1** The 512 MB limit does not bound the parsed JSON (`project_container.rs:367`): one lower limit, with F1.
- [x] **C2** Both. A heatmap grid's columns times rows has no limit (`heatmap_grid.rs`, `cells_of`).
- [x] **C3** SVG layers up to 5 by 5 times the canvas; embedded svgz; nesting on a 2 MB stack (`raster.rs:75`).
- [x] **C4** Engauge: the whole file is parsed again for each coordinate system (`import_registry.rs:159`).
- [x] **C5** PDF forms that call forms: depth is limited, steps are not (`plottracer-pdf` `drawing.rs:186`, `text.rs:443`).
- [x] **C6** Tuples times group names (`plot_data_read_v4.rs:198`); axis sets times unbound names (`starry_import.rs:254`).
- [x] **C7** gunzip overshoots its limit about four times (`project_container.rs:129`).

## The window: only in the Rust app

- [x] **W1** Undo or Redo clicked while a typed field is open undoes the wrong step, then commits the text (`top_bar.rs:97`). Probably egui's `surrender_focus_on: Presses`.
- [x] **W2** A drag on the figure leaves the keyboard in the last text field: Delete edits the name (`keys.rs:109`). Same setting.
- [x] **W3** Escape that closes Help or the names window also acts on the figure beneath (`keys.rs:130`, `canvas_cards.rs:115`).
- [x] **W4** A large heatmap's table is worked out again every frame (`heatmap_panel.rs:272`, `:406`, `:474`).
- [x] **W5** A series color typed as hex, then Escape, is no undo step and not unsaved work (`series_panel.rs:155`).
- [x] **W6** Plausible: closed geometry on up to 2000 points near cubic, on the drawing thread (`analysis.rs:171`).

## The window: both apps

- [x] **B1** Shift-click on the active line's header leaves it looking selected (`table_actions.rs:183`).
- [x] **B2** "Swap which color rises" is not a step and not unsaved work (`figure_controls.rs:93`).
- [x] **B3** Arrows on a selection over several lines move only the active line's points; Delete takes all (`keys.rs:189`).
- [x] **B4** Picked heatmap cells and boundary are kept by number when boundaries change (`heatmap.rs:361`).
- [x] **B5** A calibration value opened and left as it was undoes the calibration (`calibration.rs:278`).
- [x] **B6** Calibrate on a heatmap is two undo steps (`calibration.rs:127`).
- [x] **B7** Cancel on the challenge's first screen closes the open figure (`challenge.rs:435`).
- [x] **B8** Plausible: offered category names survive an undo (`calibration.rs:120`).

## The engine: wrong data

- [x] **R2** again, with the fix: `reread_cells()` after `transform_all_pixels` in `take_edited_image`. The grid's own axis stamp is not mapped either, so the panel says the axes moved.
- [x] **E1** Both. A stacked segment takes its base from the same row of the other series, not the same category (`calibration_session.rs:2895`, `calibrationSession.ts:6853`).
- [x] **E2** Both. An exploded pie slice's apex stays behind in a picture edit (`calibration_session.rs:3155`, `.ts:8187`).
- [x] **E3** Both. A flip turns the direction of rotation round: a 25% slice becomes 75%; polar and recorder too (same function).
- [x] **E4** Both. Histogram detection after one edge placed by hand shifts every bin (`calibration_session.rs:5147`, `.ts:5657`).
- [x] **E5** Both. An old curve fit is exported beside changed points (`analysis.rs:86`, `export_assembly.rs`).
- [x] **E6** Both. Bar position limits are rounded by the value axis (`csv_export.rs:451`, `csvExport.ts:485`).
- [x] **E7** Both. Python, R and MATLAB: two series names can become one variable, and a name can be a reserved word (`table_formats.rs:238`).
- [x] **E8** Both. Contour JSON leaves out the measurements (`export_assembly.rs:150`).
- [x] **E9** Both. Polynomial fit refuses data with small x: absolute pivot limit (`curve_fit.rs:33`).
- [x] **E10** Both. The values worked out at the data area's corners were rounded to a tenth of a label step. They were never used: the calibration takes the labels as printed (`calibration_from_labels`), and with those values scrambled every app test still passed. Rounding removed.
- [x] **E11** Both. XLSX refuses a series called History or 5' (`xlsx_export.rs:49`).

## The engine: size and time

- [x] **S1** Find lines takes some 150 to 200 bytes a pixel: a 24 MP picture about 4 GB (`find_lines/graph.rs:51`, estimated). Before any web release.
- [x] **S2** Find lines can run for minutes and is not stopped when given up (`dots.rs:199`, `raster.rs:235`, `from_drawing.rs:472`).
- [x] **S3** Undo keeps up to 100 whole documents (`calibration_session.rs:1476`).
- [x] **S4** Plausible: color key box over a whole figure (`color_bar.rs:128`); a scan per ink on photographs (`auto_extract.rs`).

## Not read by anyone

Engine: canvas_click_route, canvas_overlays, canvas_view, guidance_tip, keyboard_actions, trace_challenge, tool_mode,
the calibration card's models, the glyph files and some small ones. Wasm: banded, fit, grid, heatmap_grid, nonlinear,
simple, ticks. Core: export_precision, export_values, display_precision, measurement_values, axes/image, axes/types.
The insides of hayro, tiff and image.
