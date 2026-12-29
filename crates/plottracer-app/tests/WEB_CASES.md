# Today's window tests, case by case

Every case of `ui/__tests__/*.e2e.test.ts`, with what the Rust app does about it. The number after the title is its line in that file.

| Verdict | Cases | Meaning |
|---|---|---|
| covered | 151 | a Rust test already asserted the same |
| ported | 320 | present but not tested; now a walk. 245 name a walk that was seen failing for one small mistake made in the app's wiring (one that stopped at most a dozen walks), though not always a mistake in what the case is about; the line says so at its end |
| fixed | 8 | different or missing; repaired, with a walk seen failing first |
| visual | 27 | present, by reading the code and the side by side pictures; not asserted by a test |
| n/a | 21 | Electron, browser or website internals |

Together 527. Tests are named as program::test; the programs stand in this folder. What such mistakes got past all of these is held by `wiring.rs`.

## Faults of the web app, kept right here

- Del on a point that has error bars leaves the bars' ends in the record, unseen, and saves them (the case at line 9232). Its test looks at the table only.
- A figure that waits behind a new graph is lost without a question when another picture is opened (paged::the_work_that_waits_behind_another_graph_is_asked_about).
- The heatmap matrix is upside down when the rows were counted from the top (heatmap::the_matrix_stands_as_the_figure_does_when_the_rows_were_counted_from_the_top).


## Workspace: XY axes (workspace)

- **ported** completes a full 4-point calibration and reads back an exact data point (646): web_cases_xy::four_points_calibrate_and_a_click_reads_exactly
- **ported** registers the next calibration click even when it lands on an already-placed handle (shared X1/Y1 origin) (656): web_cases_xy::a_click_on_a_placed_handle_is_the_next_step_s_click
- **ported** offers a "reuse pixel" shortcut for the shared-origin case instead of requiring a second click (681): web_cases_xy::a_placed_pixel_is_offered_for_the_step_that_shares_it (seen failing)
- **covered** drags a placed data point without duplicating it, updating its live data readout (710): canvas::a_dragged_point_shows_where_it_is_and_is_recorded_where_it_is_dropped
- **ported** dragging a calibration handle loses the calibration, and Calibrate reads the existing data with the new handle (726): web_cases_xy::a_moved_handle_loses_the_calibration_and_the_table_waits_greyed (seen failing)
- **ported** while Not calibrated the table keeps its rows with the last values greyed out, and Calibrate reads them again (748): web_cases_xy::a_moved_handle_loses_the_calibration_and_the_table_waits_greyed (seen failing)
- **ported** a one-pixel nudge of a calibration handle loses the calibration too (checkpoint 127) (772): web_cases_xy::a_nudge_of_a_handle_loses_the_calibration_too (seen failing)
- **ported** after calibration the card is folded, and the Calibrate tool on the rail opens it again (797): web_cases_xy::calibrate_picks_no_tool_and_the_card_opens_with_none_picked (seen failing)
- **ported** a calibration point can be placed at any time: press its chip, then click the figure (806): web_cases_xy::any_step_can_be_placed_first_by_its_chip (seen failing)
- **ported** does NOT nudge a data point with the arrows outside a data-editing mode (v0.6 gate) (827): web_cases_xy::the_arrows_move_a_point_only_where_points_are_edited
- **ported** still pans the background after marker interactions (841): web_cases_xy::a_moved_handle_loses_the_calibration_and_the_table_waits_greyed (seen failing)

## Workspace: tool mode (workspace)

- **ported** Calibrate picks no tool: the next step is the user's, and a click on the figure adds nothing (866): web_cases_xy::calibrate_picks_no_tool_and_the_card_opens_with_none_picked (seen failing)
- **ported** Data extraction opens its card with nothing picked; a click adds nothing until Place points is picked (887): web_cases_xy::calibrate_picks_no_tool_and_the_card_opens_with_none_picked (seen failing)
- **ported** the card keeps every tool in its place, greyed where it does not apply: a box plot offers Color trace since 3.5, and Place points (913): web_cases_bars::a_box_plot_offers_color_trace_and_place_points (seen failing)
- **ported** Pan mode makes clicks inert and turns a would-be handle drag into a background pan instead (933): web_cases_xy::pan_makes_clicks_inert_and_a_drag_on_a_handle_a_pan
- **ported** switching back to Calibrate mode after calibration ignores clicks (no stray points) but still allows handle drags, which lose the calibration (952): web_cases_xy::a_click_in_calibrate_after_calibration_adds_nothing (seen failing)
- **ported** adds a point back into curve order, not at the end (insert-in-place, v1.1 #1) (973): web_cases_xy::a_point_goes_into_curve_order_and_nearest_sorts_a_scattered_one (seen failing)
- **ported** reorders points into a nearest-neighbour path with Sort ↝ nearest, undoable (checkpoint 130) (987): web_cases_xy::a_point_goes_into_curve_order_and_nearest_sorts_a_scattered_one (seen failing)
- **ported** numbered keyboard shortcuts (1/2/3) switch tool mode, ignored while a text input has focus (1018): web_cases_xy::numbers_pick_tools_but_not_while_a_value_is_typed

## Workspace: Bar axes (workspace)

- **ported** walks a 4-step calibration - two axes - and reads back a bar dragged corner to corner (1095): web_cases_bars::a_bar_is_dragged_corner_to_corner_after_a_walk_over_two_axes (seen failing)
- **ported** after Del takes back a bar, the next drag is a bar again, never an error cap (1114): web_cases_bars::a_bar_taken_back_leaves_the_next_drag_a_bar (seen failing)
- **ported** dragging a Bar calibration handle loses the calibration, and Calibrate reads the data with it (1143): web_cases_bars::a_moved_bar_handle_loses_the_calibration_and_calibrate_reads_again (seen failing)
- **ported** tells you to drag corner to corner, never "anywhere on the image" (1167): web_cases_bars::a_bar_is_dragged_corner_to_corner_after_a_walk_over_two_axes (seen failing)
- **ported** a bar that does not reach the baseline reports its value AND says so (1197): web_cases_bars::a_bar_short_of_the_baseline_keeps_its_value_and_says_so (seen failing)
- **ported** a bar value is edited in place, and the reading is marked as the user\u2019s (1238): web_cases_bars::a_typed_bar_value_is_marked_as_the_user_s (seen failing)
- **ported** the empty-table hint sends a bar chart to Data extraction (4), naming no tool in it (1258): web_cases_bars::an_empty_table_sends_to_data_extraction_and_names_no_tool
- **ported** ...and a Box Plot the same way, never to a tool its card greys (1267): web_cases_bars::an_empty_table_sends_to_data_extraction_and_names_no_tool
- **ported** "Stacked bars" is a TYPE now, not a question on Bar (1282): web_cases_bars::stacking_is_a_type_and_reads_each_segment_s_height (seen failing)
- **ported** the per-series "Stack group" field is gone from every type (1311): web_cases_bars::stacking_is_a_type_and_reads_each_segment_s_height (seen failing)
- **ported** a stacked segment reads its own height, on the type that owns it (1320): web_cases_bars::stacking_is_a_type_and_reads_each_segment_s_height (seen failing)
- **ported** the "Stacked bars" question is Bar-only -- absent for an XY chart (1332): web_cases_bars::stacking_is_a_type_and_reads_each_segment_s_height (seen failing)
- **ported** the category axis is part of the WALK - the step asks for it by name (1348): web_cases_bars::the_card_walks_from_calibrating_to_the_categories_to_done (seen failing)
- **ported** THE WALK: two value clicks, two category clicks, and a count (1370): web_cases_bars::the_card_walks_from_calibrating_to_the_categories_to_done (seen failing)
- **ported** E2: the ending marks the categories, and the finished card is ONE row (1394): web_cases_bars::the_card_walks_from_calibrating_to_the_categories_to_done (seen failing)
- **ported** unfolding a FINISHED card shows BOTH stages at once - the review view (1409): web_cases_bars::the_card_walks_from_calibrating_to_the_categories_to_done (seen failing)
- **ported** the calibration card in three states: calibrating, the Categories step on the heading, done (1425): web_cases_bars::the_card_walks_from_calibrating_to_the_categories_to_done (seen failing)
- **ported** the tick convention is the HEATMAP's words, and switching it moves the marks (1478): web_cases_bars::the_tick_convention_moves_the_marks (seen failing)
- **visual** E6: the drag fact survives as the convention control's tooltip, not as prose (1492): hover text only: the tip stands on the convention control (category_axis card)
- **ported** offers no common origin (v2.7): Cat 1 is a category tick mark, clicked on its own (1512): web_cases_bars::a_bar_is_dragged_corner_to_corner_after_a_walk_over_two_axes (seen failing)
- **fixed** a declined common origin does not follow you to the next graph type (1539): web_cases_bars::the_shared_corner_is_offered_anew_with_each_graph_type (the declined shared corner followed the user to the next type and document)
- **ported** ticking common origin while standing on the reusing step adopts the pixel (1553): web_cases_bars::the_shared_corner_ticked_and_unticked_on_its_own_step (seen failing)
- **ported** selecting a cell in another series' column and pressing Del deletes THAT series' point (1576): web_cases_bars::del_in_another_series_column_deletes_that_series_point (seen failing)
- **ported** unticking common origin puts back a step that takes a value (1611): web_cases_bars::the_shared_corner_ticked_and_unticked_on_its_own_step (seen failing)
- **ported** ticking common origin does not discard a pixel you placed by hand (1632): web_cases_bars::ticking_the_shared_corner_keeps_a_pixel_placed_by_hand_and_a_typed_value (seen failing)
- **ported** ticking common origin where nothing is shared leaves your typed value alone (1658): web_cases_bars::ticking_the_shared_corner_keeps_a_pixel_placed_by_hand_and_a_typed_value (seen failing)
- **covered** is absent on a graph type with no categories (1679): calibration::an_xy_figure_from_its_own_prompts: an XY walk has no categories step
- **visual** the fold-out's controls are absent, not merely restyled (1692): the controls are not drawn at all while the card is folded: calibration_card.rs

## Workspace: Bar auto-extract by colour (v2.0 Phase 7) (workspace)

- **ported** finds every bar by its OWN colour and recovers the published values -- not a midpoint (1750): web_cases_extraction::every_bar_is_read_by_its_own_color_and_the_series_wears_it (seen failing)
- **ported** gives the series the colour it was traced from, same as every other By-colour trace (1795): web_cases_extraction::every_bar_is_read_by_its_own_color_and_the_series_wears_it (seen failing)
- **ported** picking a colour puts it on an empty series straight away, before any trace (1817): web_cases_extraction::a_picked_color_is_on_an_empty_series_before_any_trace (seen failing)
- **ported** leaves the swatch alone once the series holds readings, so the new-colour offer still fires (1844): web_cases_extraction::every_bar_is_read_by_its_own_color_and_the_series_wears_it (seen failing)

## Workspace: Candlestick (workspace)

- **ported** asks for four marks by name, and draws the candle only when all four are placed (1890): web_cases_bars::a_candle_takes_four_marks_by_name_and_its_direction_from_the_figure (seen failing)
- **ported** takes its direction from the figure, not from the click order (1918): web_cases_bars::a_candle_takes_four_marks_by_name_and_its_direction_from_the_figure (seen failing)
- **ported** files its four values under a category, in the table the rest of the family uses (1954): web_cases_bars::a_candle_takes_four_marks_by_name_and_its_direction_from_the_figure (seen failing)
- **ported** refuses error bars at the tool, naming what it already reports (2010): web_cases_bars::a_candle_takes_four_marks_by_name_and_its_direction_from_the_figure (seen failing)

## Workspace: Box Plot / Point Groups (workspace)

- **ported** is a first-class dropdown type (checkpoint 107): selecting it auto-carries the groups, no hidden toggle (2052): web_cases_types::five_clicks_file_one_box_and_the_next_click_starts_another (seen failing)
- **ported** files 5 clicks into one tuple, the tips bar and table tracking the cursor, then rolls over to a new box (2075): web_cases_types::five_clicks_file_one_box_and_the_next_click_starts_another (seen failing)
- **ported** removeLastPoint clears the tuple slot and walks the cursor back (2104): web_cases_types::del_walks_the_box_back_a_mark (seen failing)
- **ported** removing a point from a complete tuple makes its box-and-whisker glyph disappear again (2123): web_cases_types::del_walks_the_box_back_a_mark (seen failing)
- **ported** leaves a new box unnamed (dash at rest), and lets its category be named inline (v2.0) (2149): web_cases_types::a_box_is_named_in_its_row_and_keeps_the_name (seen failing)
- **ported** files its five values under the categories, in the family's own table (v2.5) (2189): web_cases_types::five_clicks_file_one_box_and_the_next_click_starts_another (seen failing)
- **ported** deletes a whole box with the row ✕, and undo restores it (checkpoint 129) (2210): web_cases_types::a_whole_box_is_deleted_by_its_cross_and_undo_brings_it_back (seen failing)

## Workspace: Polar axes (workspace)

- **ported** walks a 3-step calibration where the origin needs no typed value, then reads back r and θ (2262): web_cases_types::polar_reads_r_and_theta_and_follows_a_moved_handle (seen failing)
- **ported** a TILTED polar figure is read from its own shape, once the card is told (2298): web_cases_types::a_tilted_polar_figure_is_read_from_its_own_shape
- **ported** Direction is not offered for a tilted figure - the frame measures it (2322): web_cases_types::a_tilted_polar_figure_is_read_from_its_own_shape
- **ported** dragging the P2 handle loses the calibration, and Calibrate reads the data with it (2329): web_cases_types::polar_reads_r_and_theta_and_follows_a_moved_handle (seen failing)

## Workspace: Ternary axes (workspace)

- **ported** walks a 3-step calibration naming each corner as the figure does, then reads back a, b, c (2377): web_cases_types::ternary_names_its_corners_and_follows_a_moved_one (seen failing)
- **ported** dragging the second corner loses the calibration, and Calibrate reads the data with it (2403): web_cases_types::ternary_names_its_corners_and_follows_a_moved_one (seen failing)

## Workspace: Map axes (workspace)

- **ported** walks a 2-step calibration where only P2 needs a typed value, then reads back X and Y (2448): web_cases_types::a_map_needs_one_length_and_follows_a_moved_end (seen failing)
- **ported** dragging the P2 handle loses the calibration, and Calibrate reads the data with it (2486): web_cases_types::a_map_needs_one_length_and_follows_a_moved_end (seen failing)

## Workspace: Circular Chart Recorder axes (workspace)

- **ported** walks a 5-step calibration mixing value-less and 1-2 value steps, gating Calibrate on the global field (2561): web_cases_types::a_chart_recorder_needs_its_start_time_and_a_moved_handle_changes_only_the_time (seen failing)
- **ported** dragging the (T0,R1) handle changes the time reading but not the radius (r never depends on it) (2613): web_cases_types::a_chart_recorder_needs_its_start_time_and_a_moved_handle_changes_only_the_time (seen failing)

## Workspace: project save/load and CSV export (checkpoint 25) (workspace)

- **ported** shows what an import could not bring, and drops the notice with that figure (v1.5) (2714): web_cases_documents::what_an_import_could_not_bring_is_said_and_goes_with_its_figure (seen failing)
- **covered** a .dig holding several coordinate systems offers them all rather than opening one (v2.5) (2757): documents::another_programs_project_is_chosen_from_when_it_holds_several_figures
- **ported** a saved Bar chart whose bars all float reopens as a Span chart, and says so (2836): web_cases_documents::a_saved_bar_chart_of_floating_bars_reopens_as_a_span_chart (seen failing)
- **ported** saves a calibrated project to disk with the expected shape (2882): web_cases_documents::a_saved_project_holds_the_figure_the_points_and_what_wrote_it (seen failing)
- **ported** saves the project as a real .zip container and reopens it (checkpoint 94) (2919): web_cases_documents::a_saved_project_holds_the_figure_the_points_and_what_wrote_it (seen failing)
- **ported** persists an interpolation-assist curve (anchors + derived fill) through save/reopen (checkpoint 120) (2945): web_cases_documents::a_curve_of_guide_points_comes_back_whole
- **ported** records, shows, and persists crop provenance (checkpoint 95) (2978): web_cases_documents::a_crop_is_named_beside_the_figure_and_saved_with_it (seen failing)
- **covered** opens a multi-page PDF, renders a page, and navigates pages (checkpoint 96) (3019): paged::a_pdf_opens_at_its_first_page_and_its_pages_are_turned_in_the_bottom_bar
- **covered** opens a multipage TIFF through the same paged-source pager, and navigates pages (B7) (3052): paged::a_tiff_of_several_pages_is_a_document_too
- **covered** cites the PDF source + page in provenance, and it persists through save/reopen (checkpoint 97) (3077): documents::the_source_document_is_saved_with_the_project_and_comes_back and paged::a_project_reopened_still_has_its_document_and_its_drawing
- **ported** V19: a PDF page records how it was drawn, and every image edit after it, in order; Undo takes the last one away (3119): web_cases_documents::a_page_s_edits_are_recorded_in_order_and_undo_takes_the_last_away (seen failing)
- **covered** V1-V4a: the calibration card says whether the captured figure is drawn, a picture, or partly each (3168): paged::a_figure_drawn_in_its_pdf_says_so_and_is_read_from_its_drawing; the other two sentences are the engine goldens'
- **ported** Automatic axis detection places the calibration points with their printed numbers, and leaves them for Calibrate (3223): web_cases_area::a_drawn_figure_is_detected_with_its_scales_its_frame_and_the_shared_corner (seen failing)
- **covered** Automatic axis detection reads a picture too: the same button, ChartDete and PaddleOCR underneath (3272): auto_axes::an_xy_figure_is_calibrated_from_its_own_labels
- **ported** Automatic axis detection on a histogram places X1, X2, Y1 and Y2, and Calibrate takes them (3294): web_cases_more::a_histogram_s_axes_are_detected_from_its_picture (seen failing)
- **covered** Automatic axis detection on a bar chart places P1, P2, Cat 1 and Cat n with the count of categories (3322): auto_axes::a_bar_figure_with_its_categories_and_their_names
- **covered** the category names detection read: Calibrate offers them on the Names row, with no card popping up; Use them writes them, the row goes back to Read labels, and a bar on the first category is named Day 3 (3356): auto_axes::a_bar_figure_with_its_categories_and_their_names and auto_axes::names_are_checked_corrected_and_read_again_at_another_angle
- **covered** the category names detection read: Check them opens the review card with them, Day 3 to Day 21, and its Cancel withdraws the offer (3372): auto_axes::a_bar_figure_with_its_categories_and_their_names and auto_axes::names_are_checked_corrected_and_read_again_at_another_angle
- **ported** given Cat 1 and Cat n clicked by hand, Calibrate offers no names and opens no review card (3383): web_cases_area::categories_clicked_by_hand_bring_no_offer_of_names (seen failing)
- **ported** the Categories stage in rows: the count said once on the heading, then Ticks at and Names, and no # Series box (3400): web_cases_bars::the_card_walks_from_calibrating_to_the_categories_to_done (seen failing)
- **ported** the calibration card asks for the data area first: a drag round the plot marks it, and the walk moves on to X1 (3415): web_cases_area::the_card_asks_for_the_data_area_first_and_a_mere_click_marks_none
- **ported** the data area's corners move while the calibration card is open, and not once it is folded (3434): web_cases_area::its_corners_move_only_while_the_card_is_open (seen failing)
- **ported** picking the Data area chip again asks for the drag again, and the new rectangle replaces the old (3452): web_cases_area::its_chip_asks_for_it_again_and_is_put_down_with_the_card (seen failing)
- **ported** Automatic axis detection marks a drawn figure's frame as the data area, also where it runs past the last label (3466): web_cases_area::a_drawn_figure_is_detected_with_its_scales_its_frame_and_the_shared_corner (seen failing)
- **ported** every graph type gets the data area first: on a polar, ternary, map, circular chart recorder, spider and pie figure the card asks for it before the first point (David, 2026-11-02) (3490): web_cases_area::every_type_asks_for_it_first_and_a_change_of_type_keeps_it (seen failing)
- **ported** a graph type change to a polar figure keeps the data area too: the same picture, the same rectangle (3498): web_cases_area::every_type_asks_for_it_first_and_a_change_of_type_keeps_it (seen failing)
- **ported** a graph type change keeps the data area: the same picture, the same rectangle (3508): web_cases_area::every_type_asks_for_it_first_and_a_change_of_type_keeps_it (seen failing)
- **ported** a picked Data area chip is put down when the user leaves the card, so a later visit does not swallow clicks (3518): web_cases_area::its_chip_asks_for_it_again_and_is_put_down_with_the_card (seen failing)
- **covered** Automatic axis detection that fixes no point says so in the bottom bar, with the warning triangle (3530): auto_axes::what_could_not_be_read_is_said_with_the_warning_sign_and_goes_with_its_gesture
- **covered** a refusal in the bottom bar goes when another tool is picked, and does not follow the user to the next figure (3546): auto_axes::what_could_not_be_read_is_said_with_the_warning_sign_and_goes_with_its_gesture
- **covered** bundles the source PDF into the saved project, and restores it (checkpoint 104) (3566): documents::the_source_document_is_saved_with_the_project_and_comes_back and paged::a_project_reopened_still_has_its_document_and_its_drawing
- **ported** opening an example while a PDF is open drops the stale source PDF (post-v0.4 audit - D1) (3608): web_cases_documents::an_example_or_another_picture_lets_a_page_s_document_go (seen failing)
- **covered** opens a PDF dropped onto the canvas, not just via the dialog (checkpoint 98 - T1) (3657): documents::a_dropped_file_is_told_by_what_it_holds
- **ported** dropping an image while a PDF is open clears the stale PDF + provenance (checkpoint 98 - T2) (3671): web_cases_documents::an_example_or_another_picture_lets_a_page_s_document_go (seen failing)
- **ported** re-opens a PDF after closing one via an image, without breaking (checkpoint 100 - T4) (3689): web_cases_documents::an_example_or_another_picture_lets_a_page_s_document_go (seen failing)
- **ported** shows an error instead of saving when the axes aren't calibrated yet (3712): web_cases_documents::an_uncalibrated_figure_is_not_saved_and_says_why
- **ported** opens a previously saved project, restoring calibration, the data point, and the image (3722): web_cases_documents::a_saved_project_holds_the_figure_the_points_and_what_wrote_it (seen failing)
- **ported** saves and reopens a recorded measurement (checkpoint 56) (3743): web_cases_documents::a_measurement_is_saved_and_its_ends_move_by_the_arrows (seen failing)
- **ported** nudges a recorded measurement vertex with the arrow keys, re-deriving its value (checkpoint 128) (3770): web_cases_documents::a_measurement_is_saved_and_its_ends_move_by_the_arrows (seen failing)
- **ported** appends a Measurements block to the exported CSV (checkpoint 56) (3795): web_cases_documents::a_flat_series_is_exported_with_its_pixels_and_its_measurements
- **ported** exports a small-magnitude value at its true resolution, not a zero (v1.0 export blocker) (3819): web_cases_documents::a_small_value_is_exported_at_its_own_resolution
- **covered** Ctrl+S reports a failed save too, not just the button (audit F6b) (3860): documents::a_file_that_cannot_be_written_is_said_so_and_stays_unsaved
- **covered** a save that FAILS says so, instead of looking like it worked (audit F6) (3881): documents::a_file_that_cannot_be_written_is_said_so_and_stays_unsaved
- **visual** the rule above the figure-snapshot heading is actually DRAWN (audit F2) (3906): the rule is drawn: export_menu.rs
- **covered** saves a PNG snapshot as real binary bytes (checkpoint 93) (3932): documents::the_figure_is_saved_as_a_picture_without_what_floats_over_it
- **covered** derives the snapshot filename from the source image (checkpoint 93) (3954): documents::the_figure_is_saved_as_a_picture_without_what_floats_over_it
- **ported** exports every series side by side when the scope is "All series" (checkpoint 60) (3977): web_cases_documents::all_series_stand_side_by_side_under_their_names (seen failing)
- **covered** exports TSV (tab-delimited) via the format menu (checkpoint 61) (4002): documents::every_export_format_is_written_from_the_menu
- **covered** exports structured JSON via the format menu (checkpoint 61) (4018): documents::every_export_format_is_written_from_the_menu
- **covered** exports an R data.frame via the format menu (v1.1 #3) (4038): documents::every_export_format_is_written_from_the_menu
- **ported** says what an export will NOT carry, before a format is chosen (4058): web_cases_documents::the_export_menu_says_what_an_export_leaves_out
- **covered** copies the extracted data to the clipboard in the chosen format (v1.1 #4) (4076): documents::an_export_is_copied_as_the_menu_and_the_settings_say
- **ported** exports a flat (ungrouped) dataset to CSV with the expected header and rows (4095): web_cases_documents::a_flat_series_is_exported_with_its_pixels_and_its_measurements
- **ported** exports a Box Plot (Point Groups) dataset to CSV as one row per category (4127): web_cases_documents::a_box_plot_and_a_bar_chart_are_exported_by_their_categories (seen failing)
- **ported** a plain Bar chart exports a Category column and its DERIVED Value (v2.0) (4178): web_cases_documents::a_box_plot_and_a_bar_chart_are_exported_by_their_categories (seen failing)
- **covered** the empty-table hint agrees with the tips bar about what a click does (v1.3) (4230): sidebar::before_anything_is_read_the_table_says_how_to_start
- **ported** offers auto-extract on a Bar chart, By colour only (v2.0 Phase 7) (4250): web_cases_extraction::every_bar_is_read_by_its_own_color_and_the_series_wears_it (seen failing)
- **changed in 3.5** a Box Plot refused Colour trace (4283); its boxes are read now: boxes::color_trace_reads_the_boxes_of_one_color
- **ported** A2 - clicking a cell selects THAT cell's series, not whichever was active (4317): web_cases_more::a_cell_picks_the_series_it_stands_in (seen failing)
- **covered** A5 - opening an editor moves nothing the user is not editing (4361): sidebar::opening_a_cell_moves_nothing_and_changes_nothing
- **ported** types a category name and prefills it into the next series (v1.3 #9) (4411): web_cases_more::a_category_s_name_is_there_for_the_next_series_and_in_the_file (seen failing)
- **ported** extracts multiple figures from one PDF source and flips between them (checkpoint 110) (4499): web_cases_more::figures_taken_from_the_pages_of_one_document_are_saved_together and documents::several_figures_are_stepped_through_named_removed_and_saved (seen failing)
- **ported** saves and reopens a MULTI-FIGURE project - every figure, its type, name and active index (checkpoint 115) (4569): web_cases_more::figures_taken_from_the_pages_of_one_document_are_saved_together and documents::several_figures_are_stepped_through_named_removed_and_saved (seen failing)
- **ported** saves a figure captured AFTER a page flip - no stale-session error (audit H1) (4639): web_cases_more::figures_taken_from_the_pages_of_one_document_are_saved_together and documents::several_figures_are_stepped_through_named_removed_and_saved (seen failing)

## Workspace: Segment Fill auto-trace (checkpoint 26) (workspace)

- **ported** the tool-rail button (Data extraction, since v2.7) is disabled until calibrated (4681): web_cases_extraction::a_series_is_added_and_named_on_the_card_and_each_keeps_its_points (seen failing)
- **ported** the automatic tools are greyed for categorical Line, unlike Place Point (4689), and those that do not read boxes for Box Plot: web_cases_bars::a_box_plot_offers_color_trace_and_place_points (seen failing)
- **ported** Colour trace finds nothing under a masked area, though the eyedropper still picks the ink there (4737): web_cases_extraction::a_mask_hides_the_ink_from_the_trace_and_not_from_the_pipette (seen failing)
- **ported** traces a real curve from a single seed click without erroring, adding a plausible number of points (4799): web_cases_extraction::a_filled_curve_is_joined_in_runs_with_the_threshold_in_the_box
- **ported** the threshold input is live: an edited value is used by the next trace (4865): web_cases_extraction::a_filled_curve_is_joined_in_runs_with_the_threshold_in_the_box

## Workspace: Interpolation-assist (checkpoint 120) (workspace)

- **ported** is disabled until calibrated, then enabled (4886): web_cases_extraction::guide_points_make_rows_that_are_read_only (seen failing)
- **ported** fills a derived curve from a few guide points (more points than were clicked) (4893): web_cases_extraction::guide_points_make_rows_that_are_read_only (seen failing)
- **ported** marks derived rows in the table and refuses to edit them (v1.3) (4912): web_cases_extraction::guide_points_make_rows_that_are_read_only (seen failing)
- **covered** a derived row cannot be SELECTED, so the arrow keys can never move it (4958): sidebar::what_the_spline_made_is_italic_and_cannot_be_picked_or_typed_over
- **covered** does not offer "Edit value…" on a derived point (the second door, v1.3) (4997): sidebar::what_the_spline_made_is_italic_and_cannot_be_picked_or_typed_over
- **ported** exports the anchor/interpolated role alongside the data (v1.3) (5043): web_cases_extraction::guide_points_make_rows_that_are_read_only (seen failing)
- **ported** shortcut 4 opens the Data extraction card once calibrated, with nothing picked (v2.7) (5066): web_cases_xy::calibrate_picks_no_tool_and_the_card_opens_with_none_picked (seen failing)
- **covered** the Eraser tool removes a clicked data point (2026-07-22) (5077): canvas::the_eraser_takes_the_clicked_point_and_every_point_in_its_box
- **ported** walks anchors with Q/W and deletes the selected anchor, refitting the curve (5092): web_cases_extraction::guide_points_make_rows_that_are_read_only (seen failing)
- **fixed** a guide click UNDER the auto-extract card still places a point (card is click-through) (5125): web_cases_extraction::a_guide_is_placed_under_the_card_s_empty_part and web_cases_heatmap::a_span_has_an_error_at_each_end (the card's words took the press meant for the figure)

## Workspace: Curve Fit & Geometry panels (checkpoint 27) (workspace)

- **ported** the Curve Fit and Geometry panels only appear for XY axes (5163): web_cases_analysis::bars_have_neither_a_fit_nor_a_geometry and web_cases_errors::bins_have_a_slope_and_neither_a_fit_nor_a_geometry (seen failing)
- **ported** fits an exact line, shows the result, and Clear Fit removes it (5185): web_cases_analysis::an_exact_line_is_fitted_cleared_and_comes_back_with_its_project (seen failing)
- **ported** offers nonlinear models, and Degree only where degree means something (v1.5) (5205): web_cases_analysis::a_model_with_no_degree_has_no_degree_box_and_one_the_data_cannot_bear_is_refused (seen failing)
- **ported** refuses a model the data cannot support, naming what it needs (v1.5) (5239): web_cases_analysis::a_model_with_no_degree_has_no_degree_box_and_one_the_data_cannot_bear_is_refused (seen failing)
- **ported** shows no R² for a flat series, and says why (v1.5.1) (5275): web_cases_analysis::a_flat_series_has_no_r_squared_and_says_why (seen failing)
- **ported** an unsettled fit says so in the exported file, not just on screen (v1.5) (5295): web_cases_analysis::a_fit_that_did_not_settle_says_so_in_the_file_too (seen failing)
- **covered** clicking the fitted curve on canvas re-opens Curve Fit to edit it (v1.1) (5340): analysis::fit_a_curve_and_read_its_geometry
- **ported** restricting to an x-range excludes points outside it (5362): web_cases_analysis::a_range_leaves_out_the_points_beyond_it (seen failing)
- **ported** computing Geometry reports arc length/area, and the closed toggle changes the area label (5377): web_cases_analysis::geometry_reads_length_and_area_and_follows_the_points (seen failing)
- **fixed** the Closed-curve toggle does not leak across a series switch (5406): web_cases_analysis::a_closed_curve_belongs_to_its_series_and_to_its_figure (the box, and the fit's controls, went along to the next series and figure)
- **ported** reports a clear stale/broken state instead of computing Geometry for fewer than 2 points (5433): web_cases_analysis::one_point_has_no_geometry_and_says_so
- **ported** geometry recomputes live as the series is edited (v1.1) (5449): web_cases_analysis::geometry_reads_length_and_area_and_follows_the_points (seen failing)
- **ported** a saved and reopened project round-trips the curve fit result (5472): web_cases_analysis::an_exact_line_is_fitted_cleared_and_comes_back_with_its_project (seen failing)

## Workspace: Grid Line Removal (checkpoint 28) (workspace)

- **ported** CANNOT BE OPENED before an image, rather than opening and then refusing (5512): web_cases_analysis::grid_removal_needs_a_picture_only_and_leaves_the_view
- **ported** is enabled the moment there IS an image (5528): web_cases_analysis::grid_removal_needs_a_picture_only_and_leaves_the_view
- **ported** is usable before calibrating -- the panel is not axes-type or calibration gated (5534): web_cases_analysis::grid_removal_needs_a_picture_only_and_leaves_the_view
- **ported** preserves the current zoom/pan (keepZoom) and clears any prior error (5545): web_cases_analysis::grid_removal_needs_a_picture_only_and_leaves_the_view
- **ported** the color and tolerance inputs are live and can be re-run without error (5560): web_cases_analysis::grid_removal_needs_a_picture_only_and_leaves_the_view

## Workspace: Auto-trace by colour (checkpoint 118) (workspace)

- **ported** is unreachable before calibration (colour trace lives inside Data extraction, v2.7) (5580): web_cases_extraction::a_series_is_added_and_named_on_the_card_and_each_keeps_its_points (seen failing)
- **ported** a bare canvas click in "By colour" mode does NOT drop a stray data point (v0.8 audit #1) (5590): web_cases_extraction::a_color_trace_reads_a_point_for_each_marker_of_the_scatter (seen failing)
- **ported** traces a curve by colour into the active series (5603): web_cases_extraction::a_color_trace_reads_a_point_for_each_marker_of_the_scatter (seen failing)
- **ported** shows a live colour-match preview while the card is open, updating with tolerance (checkpoint 121) (5622): web_cases_extraction::the_matching_pixels_follow_the_tolerance_and_the_data_area (seen failing)
- **ported** on XY Colour trace reads points only, one per marker: no shape to choose, lines are Find lines (checkpoint 122; v2.7) (5655): web_cases_extraction::a_color_trace_reads_a_point_for_each_marker_of_the_scatter (seen failing)
- **ported** Colour trace searches the data area and has no box of its own: a drag on the figure changes nothing (5683): web_cases_extraction::the_matching_pixels_follow_the_tolerance_and_the_data_area (seen failing)
- **ported** a click lands on the FIGURE through the armed-pipette banner (5709): web_cases_extraction::a_press_through_the_armed_pipette_s_words_reaches_the_figure
- **ported** the Cancel button still takes the press - the way out stays clickable (5728): web_cases_extraction::a_press_through_the_armed_pipette_s_words_reaches_the_figure
- **visual** the armed-pipette banner does not overlap the calibration card (5740): the banner stands below the calibration card (canvas_cards.rs)
- **ported** By colour: the eyedropper still samples with the region marquee always live (5763): web_cases_extraction::a_press_through_the_armed_pipette_s_words_reaches_the_figure
- **ported** the bundled scatter example traces one point per marker end to end (checkpoint 123) (5782): web_cases_extraction::a_color_trace_reads_a_point_for_each_marker_of_the_scatter (seen failing)

## Workspace: the Data extraction card, top to bottom (v2.7, David 2026-11-02) (workspace)

- **ported** given a calibrated figure, the card reads: Auto-extract, then Series with + Add over the tools, then Trace by hand, then Split a line, with lines between (5817): web_cases_extraction::the_card_reads_from_the_top_in_todays_order (seen failing)
- **ported** + Add is on the card and not in the right panel, which keeps its dropdown to pick and show the active series (5833): web_cases_extraction::the_card_reads_from_the_top_in_todays_order (seen failing)
- **ported** the Series row is a dropdown renamed on the spot: a name typed there is the series name everywhere, and picking from it makes a series active (5844): web_cases_extraction::a_series_is_added_and_named_on_the_card_and_each_keeps_its_points (seen failing)
- **ported** one colour on the card: shown at the bottom while Find lines or Colour trace is picked, the same for both, and not for a tool that reads none (5857): web_cases_extraction::the_card_reads_from_the_top_in_todays_order (seen failing)
- **ported** a colour picked from the figure shows the figure where it was picked beside it; a typed colour shows none (5873): web_cases_extraction::a_picked_color_shows_where_it_was_picked_and_a_typed_one_does_not (seen failing)
- **ported** what the picked tool said is at the very bottom of the card (5886): web_cases_extraction::the_card_reads_from_the_top_in_todays_order (seen failing)

## Workspace: analysis panels are floating Popovers (checkpoint 40) (workspace)

- **covered** the Grid Removal panel is closed by default and opens on its trigger (5906): analysis::escape_closes_the_flyout_first_and_the_picked_point_after_it; one flyout at a time by construction (rail.rs)
- **covered** Curve Fit and Geometry are independent Popovers -- opening one leaves the other closed (5925): analysis::escape_closes_the_flyout_first_and_the_picked_point_after_it; one flyout at a time by construction (rail.rs)

## Workspace: multi-dataset/series support (checkpoint 30) (workspace)

- **ported** "+ Add Series" is out of reach until calibrated: it is on the Data extraction card, whose rail button waits for the calibration (5939): web_cases_extraction::a_series_is_added_and_named_on_the_card_and_each_keeps_its_points (seen failing)
- **ported** adding a series switches the active one; each keeps its own points independently (5947): web_cases_extraction::a_series_is_added_and_named_on_the_card_and_each_keeps_its_points (seen failing)
- **covered** renaming and recoloring a series updates that series only (5964): sidebar::a_series_is_named_colored_and_deleted_after_a_question
- **covered** recolours a series from a palette swatch - no native colour dialog (checkpoint 89) (6001): sidebar::a_series_is_named_colored_and_deleted_after_a_question
- **covered** removing a series keeps at least one and falls back to a sensible active series (6015): sidebar::a_series_is_named_colored_and_deleted_after_a_question
- **ported** removing the active series clears the point selection -- a stale index must not act on the newly-active series (6031): web_cases_extraction::a_series_is_added_and_named_on_the_card_and_each_keeps_its_points (seen failing)
- **covered** Shift-clicking a DATA POINT adds it to the selection instead of replacing it (6060): canvas::shift_adds_to_the_selection_and_the_arrows_move_all_of_it_in_one_undo_step
- **ported** a saved and reopened project round-trips multiple series with their names, colors, and points (6098): web_cases_extraction::a_series_is_added_and_named_on_the_card_and_each_keeps_its_points (seen failing)
- **ported** an inactive series' points render but are not draggable -- a drag there pans the background instead (6136): web_cases_extraction::a_series_is_added_and_named_on_the_card_and_each_keeps_its_points (seen failing)
- **covered** renders an adaptive spreadsheet: a column per series, per-type value dims, no pixel column (checkpoint 57) (6162): sidebar::the_points_table_selects_edits_and_takes_an_edit_back

## Workspace: Zoom Controls (checkpoint 34) (workspace)

- **ported** is disabled until an image is loaded (6194): web_cases_keys::the_zoom_slider_goes_from_end_to_end_with_the_buttons (seen failing)
- **covered** shows the fitted zoom percentage once an image loads, and opens a dropdown with Zoom In/Out/Fit/Actual Size (6202): canvas::the_zoom_menu_stays_open_while_it_is_used
- **covered** Zoom In/Out change the displayed percentage, matching the direction of the click (6216): canvas::the_zoom_menu_stays_open_while_it_is_used
- **covered** Actual Size shows exactly 100%, and Fit to Window returns to the original fitted percentage (6235): canvas::the_zoom_menu_stays_open_while_it_is_used
- **covered** the dropdown stays open after a Zoom In click, matching Ketcher's own real behavior (6252): canvas::the_zoom_menu_stays_open_while_it_is_used
- **covered** closes on an outside click (6268): canvas::the_zoom_menu_stays_open_while_it_is_used

## Workspace: Zoom Slider (checkpoint 37) (workspace)

- **ported** is present in the dropdown and sits strictly between its endpoints at the fitted zoom (6321): web_cases_keys::the_zoom_slider_goes_from_end_to_end_with_the_buttons (seen failing)
- **fixed** driving the slider to each extreme sets exactly min (5%) and max (2000%) zoom (6333): web_cases_keys::the_zoom_slider_goes_from_end_to_end_with_the_buttons (Home and End did nothing)
- **ported** stays in sync with the discrete Zoom In button (they drive the same zoom state) (6350): web_cases_keys::the_zoom_slider_goes_from_end_to_end_with_the_buttons (seen failing)

## Workspace: Alt key-tips (v1.6) (workspace)

- **covered** shows each control its own accelerator while Alt is held, and nothing before (6369): canvas::alt_shows_every_key_on_its_control_until_something_else_is_pressed
- **covered** lights up the LEFT RAIL too, not just the top bar (David) (6401): canvas::alt_shows_every_key_on_its_control_until_something_else_is_pressed
- **covered** completes the OFFICE sequence on the rail - Alt, then the badged key (6420): canvas::alt_shows_every_key_on_its_control_until_something_else_is_pressed
- **covered** the rail starts Pan, Edit image, Calibrate, numbered 0, 1, 2 straight down (6450): canvas::alt_shows_every_key_on_its_control_until_something_else_is_pressed
- **ported** drops the badges when the window loses focus mid-hold (6464): web_cases_keys::alt_badges_go_with_the_window_s_focus

## Workspace: Undo/Redo (checkpoint 38) (workspace)

- **ported** undoes and redoes a placed data point, with correct button enablement (6481): web_cases_keys::undo_and_redo_go_step_by_step_through_points_calibration_series_and_names (seen failing)
- **ported** rolls back the calibration itself with enough undos (multi-level history) (6503): web_cases_keys::undo_and_redo_go_step_by_step_through_points_calibration_series_and_names (seen failing)
- **ported** undoes and redoes adding a series (6522): web_cases_keys::undo_and_redo_go_step_by_step_through_points_calibration_series_and_names (seen failing)
- **ported** coalesces a series rename into a single undo step (blur-commit, not per keystroke) (6540): web_cases_keys::undo_and_redo_go_step_by_step_through_points_calibration_series_and_names (seen failing)
- **ported** undoes and redoes via the keyboard (Ctrl+Z / Ctrl+Shift+Z) (6556): web_cases_keys::undo_and_redo_go_step_by_step_through_points_calibration_series_and_names (seen failing)

## Workspace: Editable datapoints (checkpoint 39) (workspace)

- **ported** editing an XY data value repositions the point (data derived from the moved pixel) and is undoable (6576): web_cases_keys::a_typed_value_moves_its_point_wears_brackets_and_loses_them_when_the_point_moves (a cell also did not open on a double click shortly after another press: fixed, web_cases_xy::the_arrows_move_a_point_only_where_points_are_edited) (seen failing)
- **ported** F23: opening a value editor and clicking away leaves the reading exactly as it was (6600): web_cases_keys::a_cell_opened_and_left_keeps_its_reading (seen failing)
- **ported** A4: a value you TYPED wears square brackets; the one beside it, read off the pixels, does not (6643): web_cases_keys::a_typed_value_moves_its_point_wears_brackets_and_loses_them_when_the_point_moves (a cell also did not open on a double click shortly after another press: fixed, web_cases_xy::the_arrows_move_a_point_only_where_points_are_edited) (seen failing)
- **ported** A4: moving the point takes the brackets off - it was read off the pixels again (6683): web_cases_keys::a_typed_value_moves_its_point_wears_brackets_and_loses_them_when_the_point_moves (a cell also did not open on a double click shortly after another press: fixed, web_cases_xy::the_arrows_move_a_point_only_where_points_are_edited) (seen failing)
- **covered** leaves non-XY datapoint values read-only (no edit affordance) (6707): sidebar::dates_read_as_dates_and_are_not_typed_over; which cells open is the engine's answer, compared by its goldens

## Workspace: keyboard point nudge (checkpoint 106) (workspace)

- **ported** arrow keys nudge the selected point (zoom-scaled), and each nudge is its own undo step (6729): web_cases_keys::shifted_arrows_move_further_and_each_press_is_an_undo (seen failing)
- **ported** Del removes the selected point (6757): web_cases_keys::enter_calibrates_escape_lets_go_and_del_takes_what_is_picked

## Workspace: Enter / Esc / Del global keys (workspace)

- **ported** Enter runs calibration once all four points are placed (the "Calibrate" button) (6774): web_cases_keys::enter_calibrates_escape_lets_go_and_del_takes_what_is_picked
- **ported** Esc clears the active point selection (so a following Del deletes nothing) (6793): web_cases_keys::enter_calibrates_escape_lets_go_and_del_takes_what_is_picked
- **ported** Del removes the active measurement (the on-canvas "line") (6806): web_cases_keys::enter_calibrates_escape_lets_go_and_del_takes_what_is_picked

## Workspace: mouse model + context menu (workspace)

- **covered** Ctrl+Left pans while a tool (Place Point) is active (6852): canvas::the_middle_button_ctrl_and_space_pan_from_any_tool
- **covered** the middle button pans while a tool is active (6864): canvas::the_middle_button_ctrl_and_space_pan_from_any_tool
- **ported** a plain left-drag in a tool mode neither pans nor places a point (6875): web_cases_keys::a_plain_drag_does_nothing_and_space_and_the_middle_button_pan_off_a_point
- **ported** Space+Left pans while a tool (Place Point) is active, placing no point (6886): web_cases_keys::a_plain_drag_does_nothing_and_space_and_the_middle_button_pan_off_a_point
- **ported** a Space+Left drag starting on a marker pans without moving the point (6897): web_cases_keys::a_plain_drag_does_nothing_and_space_and_the_middle_button_pan_off_a_point
- **ported** Space is not stolen from a focused text field (the reverted-bug regression) (6910): web_cases_keys::a_plain_drag_does_nothing_and_space_and_the_middle_button_pan_off_a_point
- **ported** Space does NOT arm a pan while a control (a focused button) has focus (audit B1/C4) (6920): web_cases_keys::a_plain_drag_does_nothing_and_space_and_the_middle_button_pan_off_a_point
- **covered** right-clicking a data point offers Delete point, which removes it (6938): canvas::right_click_on_a_point_offers_what_can_be_done_with_it
- **ported** right-clicking empty canvas offers view actions (Fit to view / Reset zoom) (6952): web_cases_keys::the_empty_canvas_offers_the_views
- **ported** a middle-drag starting on a marker pans the view without moving the point (6966): web_cases_keys::a_plain_drag_does_nothing_and_space_and_the_middle_button_pan_off_a_point
- **ported** a Ctrl+Left drag starting on a marker pans without moving the point (6979): web_cases_keys::a_plain_drag_does_nothing_and_space_and_the_middle_button_pan_off_a_point
- **covered** right-clicking a data point offers Edit value, which opens its inline editor (6992): canvas::edit_value_opens_the_points_number_in_the_table
- **ported** right-clicking a measurement offers Delete measurement (7008): web_cases_keys::enter_calibrates_escape_lets_go_and_del_takes_what_is_picked

## Workspace: primary-modified keys defer to the native menu (workspace)

- **ported** Ctrl+3 does not delete a point and Ctrl+1 does not switch tools (7033): web_cases_keys::enter_calibrates_escape_lets_go_and_del_takes_what_is_picked

## Workspace: drag-and-drop / paste image (checkpoint 45) (workspace)

- **covered** loads an image dropped onto the canvas (7053): documents::a_dropped_file_is_told_by_what_it_holds
- **covered** loads an image pasted from the clipboard (Ctrl+V) (7073): documents::a_picture_or_a_copied_file_is_pasted

## Workspace: categorical line (checkpoint 101) (workspace)

- **ported** calibrates value-only, captures points, and exports Position + Value (7090): web_cases_keys::a_categorical_line_is_exported_by_position

## Workspace: capture figure (checkpoint 102) (workspace)

- **ported** gates calibration on capture, then captures the framed figure (7136): web_cases_keys::nothing_is_calibrated_before_the_figure_is_captured

## Workspace: supported-format guidance (checkpoint 65) (workspace)

- **ported** shows a first-run empty state naming the supported formats, then hides it once an image loads (7167): web_cases_keys::the_empty_window_names_what_it_reads_and_a_file_it_does_not_is_refused_by_name (seen failing)
- **ported** surfaces a clear error (not a silent no-op) when an unsupported file is dropped (7188): web_cases_keys::the_empty_window_names_what_it_reads_and_a_file_it_does_not_is_refused_by_name (seen failing)

## Workspace: Help / examples (checkpoint 46) (workspace)

- **visual** the Help ▸ About shows the app version (asked 2026-07-19) (7212): About names the version: help.rs
- **covered** the Help dropdown lists example graphs; opening one loads its image and matching graph type (7221): help::help_opens_from_its_button_and_from_f1_and_an_example_from_it; examples.rs has the same list and types
- **covered** the Line (categorical X) example loads and pre-selects its type (checkpoint 107) (7283): help::help_opens_from_its_button_and_from_f1_and_an_example_from_it; examples.rs has the same list and types
- **covered** the multi-page PDF example opens as a PDF with the page flipper (checkpoint 114) (7297): help::the_pdf_example_opens_at_its_first_page

## Workspace: calibration & safety UX (checkpoint 37) (workspace)

- **ported** reusing a placed pixel pre-fills the new value with the reused point's value (7312): web_cases_canvas::a_reused_place_brings_its_value (seen failing)
- **ported** a data point can be dropped on the origin even though a calibration handle sits there (7328): web_cases_xy::four_points_calibrate_and_a_click_reads_exactly
- **ported** CANCELLING an export does not mark the work saved (audit F8) (7341): web_cases_canvas::another_type_asks_before_unsaved_work_goes_even_after_a_canceled_export (seen failing)
- **ported** warns before discarding unsaved work when the axes type is changed (7373): web_cases_canvas::another_type_asks_before_unsaved_work_goes_even_after_a_canceled_export (seen failing)
- **covered** grid-removal eyedropper: shows a hint, then samples a color from the image (7388): analysis::the_grid_goes_and_the_color_is_picked_off_the_figure
- **ported** series eyedropper: takes the series colour from the image (checkpoint 90) (7407): web_cases_canvas::the_series_color_is_picked_off_the_figure_from_its_own_menu
- **covered** the Help dropdown closes when an example is selected (7436): help::help_opens_from_its_button_and_from_f1_and_an_example_from_it; examples.rs has the same list and types
- **covered** offers the 4-series multi-series example and loads it as an XY chart (7447): help::help_opens_from_its_button_and_from_f1_and_an_example_from_it; examples.rs has the same list and types
- **visual** the canvas cursor is a crosshair while placing points, a grab hand only when panning (7457): crosshair and hand by the same rule: canvas.rs `cursor`

## Measure card (workspace)

- **covered** folds the card out from the rail ruler and toggles it closed again (7478): analysis::measure_a_slope_a_distance_an_area_and_a_color
- **ported** measures a slope in data units after calibration and records it (7504): web_cases_canvas::a_slope_is_read_in_the_axes_units
- **ported** a measure click snaps to a data point and never moves or deletes it (v1.1) (7523): web_cases_canvas::a_ruler_snaps_to_a_point_and_leaves_it
- **ported** sets a px→unit scale and measures a distance in real units (no calibration needed) (7545): web_cases_canvas::a_scale_gives_lengths_in_its_unit_and_measurements_undo_and_redo (seen failing)
- **covered** measures a right angle as 90° (7570): analysis::measure_a_slope_a_distance_an_area_and_a_color
- **covered** closes a polygon area, gated on 3+ points (7583): analysis::measure_a_slope_a_distance_an_area_and_a_color
- **ported** undo/redo covers a recorded measurement (checkpoint 56) (7599): web_cases_canvas::a_scale_gives_lengths_in_its_unit_and_measurements_undo_and_redo (seen failing)

## Workspace: active point selection + delete (checkpoint 58) (workspace)

- **ported** clicks a data point to select it, then Del deletes just that one (7623): web_cases_canvas::a_click_picks_one_point_and_del_takes_that_one
- **ported** Del peels off the newest (auto-selected) point when nothing was clicked (7647): web_cases_canvas::a_click_picks_one_point_and_del_takes_that_one

## Workspace: Select tool (marquee range-select + bulk delete) (workspace)

- **covered** box-selects a range of points and Del removes exactly them (7685): canvas::a_box_in_select_takes_the_points_inside_it_and_del_removes_them
- **covered** a marquee over the whole canvas never selects calibration handles (7705): canvas::a_box_in_select_takes_the_points_inside_it_and_del_removes_them
- **ported** single-click selects the nearest point; Esc clears the selection (7715): web_cases_canvas::a_selection_is_counted_and_is_of_one_series (seen failing)
- **ported** switching the active series clears a marquee selection (no cross-series delete) (7728): web_cases_canvas::a_selection_is_counted_and_is_of_one_series (seen failing)
- **ported** first click activates; a second opens the fold-out; picking a mode folds in + sticks (7766): web_cases_canvas::the_ways_to_select_fold_out_and_the_picked_one_stays (seen failing)
- **visual** the Select rail button carries a fold-out arrow (7785): the corner arrow is drawn: rail.rs `foldout`
- **ported** lasso sub-mode selects the points inside a freeform loop (7790): web_cases_canvas::the_ways_to_select_fold_out_and_the_picked_one_stays (seen failing)
- **covered** whole-series sub-mode selects every point of the series on one click (7802): canvas::whole_series_takes_the_line_that_is_clicked
- **fixed** an outside click dismisses the Select sub-mode strip (7815): web_cases_canvas::the_ways_to_select_fold_out_and_the_picked_one_stays (the strip stayed open)
- **ported** a stray lasso click clears the current selection (7829): web_cases_canvas::the_ways_to_select_fold_out_and_the_picked_one_stays (seen failing)
- **visual** a fold-out card caps its height so it never spills off a short window (7847): card.rs caps the height to the window and scrolls; card::tests::a_card_is_centered_on_its_button_and_stays_in_the_window

## Workspace: resizable sidebar (checkpoint 60) (workspace)

- **covered** widens the right panel by dragging its resize handle (7862): sidebar::the_panel_is_resized_by_its_grip_and_remembers_it

## Workspace: image editing (checkpoint 62) (workspace)

- **ported** rotates the image from the fold-out card, keeping calibrated data aligned (7884): web_cases_canvas::a_turned_and_a_cropped_picture_keep_the_reading_and_come_back_by_undo (seen failing)
- **ported** crops to a dragged rectangle, keeping calibrated data aligned (checkpoint 63) (7909): web_cases_canvas::a_turned_and_a_cropped_picture_keep_the_reading_and_come_back_by_undo (seen failing)
- **ported** masks a dragged rectangle: the picture keeps its pixels, and the image and the data stay where they are (7966): web_cases_canvas::a_mask_leaves_the_picture_the_view_and_the_reading
- **covered** a crop drag can START under the fold-out card (v1.0 audit fix) (8109): analysis::a_crop_can_start_under_the_card
- **covered** a stray click while Crop is armed does not set a degenerate 0x0 crop rect (v2.0 audit) (8132): analysis::a_crop_can_start_under_the_card
- **fixed** deskews via the fine-angle slider and Auto-straighten (checkpoint 64) (8151): web_cases_canvas::the_tilt_of_the_axes_is_taken_out_of_the_picture and web_cases_documents::a_page_s_edits_are_recorded_in_order_and_undo_takes_the_last_away (a pressed slider did not take the arrow keys)
- **ported** undoes and redoes a rotate - the raster reverts with the points (audit #4) (8202): web_cases_canvas::a_turned_and_a_cropped_picture_keep_the_reading_and_come_back_by_undo (seen failing)
- **ported** undoes a crop - the raster and its provenance both roll back (re-editable crop, audit #4) (8232): web_cases_canvas::the_undone_crop_is_not_saved (seen failing)
- **covered** image editing is available BEFORE capture -- prep the raw source, then capture the clean figure (David 2026-07-21) (8270): analysis::rotate_crop_and_straighten_the_picture

## Workspace: Histogram graph type (checkpoint 66) (workspace)

- **ported** offers Histogram in the graph-type dropdown, beside XY rather than hidden behind Bar (8332): web_cases_errors::a_bin_is_its_two_corners_in_either_order_and_half_a_bin_is_not_exported (seen failing)
- **ported** captures a bin from a bar's two top corners -- both edges and the height (8380): web_cases_errors::a_bin_is_its_two_corners_in_either_order_and_half_a_bin_is_not_exported (seen failing)
- **ported** is independent of click order -- the right corner first gives the same bin (8389): web_cases_errors::a_bin_is_its_two_corners_in_either_order_and_half_a_bin_is_not_exported (seen failing)
- **ported** shows a half-captured bin as its own row with no interval invented for it (8397): web_cases_errors::a_bin_is_its_two_corners_in_either_order_and_half_a_bin_is_not_exported (seen failing)
- **ported** names its tuples "bin", not Box Plot's "box" (8406): web_cases_errors::a_bin_is_its_two_corners_in_either_order_and_half_a_bin_is_not_exported (seen failing)
- **ported** exports bins as interval + value columns, skipping a half-captured bin (8414): web_cases_errors::a_bin_is_its_two_corners_in_either_order_and_half_a_bin_is_not_exported (seen failing)
- **ported** a saved and reopened histogram comes back a Histogram, not a plain XY chart (8443): web_cases_errors::a_bin_is_its_two_corners_in_either_order_and_half_a_bin_is_not_exported (seen failing)

## Workspace: per-axes calibration options (checkpoint 68) (workspace)

- **covered** shows XY's options on the calibration card, where they can be discovered (8482): calibration::every_graph_type_has_a_walk_here: each type is walked with its own options
- **ported** reads a log Y axis correctly end to end (8490): web_cases_errors::a_log_axis_is_read_by_its_decades_and_can_be_chosen_after_calibrating (seen failing)
- **ported** defaults CCR to 1 week and Map to a bottom-left origin, matching WPD (8514): web_cases_more::a_map_starts_at_the_bottom_left_and_a_recorder_at_a_week
- **covered** offers every axes type its own options - none left hardcoded (8528): calibration::every_graph_type_has_a_walk_here: each type is walked with its own options

## Workspace: calibration geometry preview (checkpoint 84) (workspace)

- **visual** draws the X axis you implied - ink appears BETWEEN the handles (8649): the axes are drawn between the handles, live while one is dragged: overlays.rs; compared side by side in commit 6610ff0
- **visual** follows a dragged handle - live, not baked at click time (8668): the axes are drawn between the handles, live while one is dragged: overlays.rs; compared side by side in commit 6610ff0

## Workspace: changing graph type is non-destructive (checkpoint 87) (workspace)

- **ported** preserves calibration switching XY -> Histogram (identical frame) (8736): web_cases_errors::a_change_of_type_keeps_what_both_types_share_and_can_be_undone (seen failing)
- **ported** is UNDOABLE -- Ctrl+Z brings the whole old document back (8747): web_cases_errors::a_change_of_type_keeps_what_both_types_share_and_can_be_undone (seen failing)
- **ported** does full reset across an incompatible frame (Bar has different clicks) (8768): web_cases_errors::a_change_of_type_keeps_what_both_types_share_and_can_be_undone (seen failing)

## Workspace: calibration options survive calibration (checkpoint 86) (workspace)

- **ported** lets you switch Log Y after calibrating, WITHOUT losing your points (8780): web_cases_errors::a_log_axis_is_read_by_its_decades_and_can_be_chosen_after_calibrating (seen failing)
- **ported** auto-folds the card on calibrate, keeping the figure clear (8818): web_cases_errors::a_log_axis_is_read_by_its_decades_and_can_be_chosen_after_calibrating (seen failing)
- **ported** an option changed after calibration loses it, and Calibrate re-projects the values (8828): web_cases_errors::a_log_axis_is_read_by_its_decades_and_can_be_chosen_after_calibrating (seen failing)

## Workspace: the loupe shows your own points (checkpoint 83) (workspace)

- **visual** draws a placed point inside the magnifier (8876): loupe.rs draws the canvas's own scene, handles included, and keeps clear of an open card
- **visual** is not painting everywhere - an empty region still shows the image alone (8904): loupe.rs draws the canvas's own scene, handles included, and keeps clear of an open card
- **visual** shows calibration handles too - the loupe is how you place them precisely (8922): loupe.rs draws the canvas's own scene, handles included, and keeps clear of an open card

## Workspace: the loupe dodges an open tool card (2026-07-20) (workspace)

- **visual** keeps the loupe out of the Measure card when hovering in the band below it (8955): loupe.rs draws the canvas's own scene, handles included, and keeps clear of an open card
- **visual** hides the loupe while the cursor is over the click-through auto-extract card (2026-07-24) (8983): loupe.rs draws the canvas's own scene, handles included, and keeps clear of an open card

## Workspace: error capture (checkpoint 79) (workspace)

- **covered** the bundled error-bar example opens as XY, with the picker intact (C3) (9002): help::help_opens_from_its_button_and_from_f1_and_an_example_from_it; examples.rs has the same list and types
- **ported** is a rail tool, NOT a graph type - so you trace first and add error after (9016): web_cases_errors::the_name_is_asked_for_offered_and_never_chosen
- **covered** the tips bar guides the Error-bars tool instead of telling you to calibrate (v1.3) (9028): extraction::error_bars_are_found_and_a_cap_is_dragged_out_of_a_point
- **covered** Find error bars is on the card once a point exists, and says what it found and what it did not (9079): extraction::find_error_bars_records_every_end_and_answers_auto_extracts_note and extraction::a_point_with_no_error_bar_found_is_warned_of_when_another_has_one
- **covered** given one point with error bars, a point where none is found is warned as not detected, never as not drawn (9113): extraction::find_error_bars_records_every_end_and_answers_auto_extracts_note and extraction::a_point_with_no_error_bar_found_is_warned_of_when_another_has_one
- **ported** records a cap AND its mirror onto the datum's own row (9132): web_cases_errors::a_cap_and_its_mirror_stand_on_the_point_s_own_row_and_the_point_stays (seen failing)
- **ported** a cap drag must NOT drag the datum it hangs off (v1.3) (9155): web_cases_errors::a_cap_and_its_mirror_stand_on_the_point_s_own_row_and_the_point_stays (seen failing)
- **ported** the mirrored cap is a STARTING POSITION, not a symmetry claim (9183): web_cases_errors::a_cap_and_its_mirror_stand_on_the_point_s_own_row_and_the_point_stays (seen failing)
- **ported** the error joins its datum's ROW, not a series of its own (9212): web_cases_errors::a_cap_and_its_mirror_stand_on_the_point_s_own_row_and_the_point_stays (seen failing)
- **fixed** keyboard Del on a datum takes its error bar with it - the fourth delete door (2026-07-22 audit) (9232): web_cases_errors::a_cap_and_its_mirror_stand_on_the_point_s_own_row_and_the_point_stays (web fault: the caps stay in the record, unseen, and are saved; the Rust app now takes them along)
- **ported** refuses to hang a cap on nothing - a press off-datum pans instead (9258): web_cases_errors::a_cap_needs_a_point_under_the_press
- **ported** is greyed until a series has points to attach error to (v0.8, David) (9275): web_cases_errors::a_cap_needs_a_point_under_the_press
- **ported** names are derived visibly - "SD" becomes "SD upper"/"SD lower" before you drag (9293): web_cases_errors::the_name_is_asked_for_offered_and_never_chosen
- **ported** the name field starts EMPTY - we do not choose the reading for the user (9303): web_cases_errors::the_name_is_asked_for_offered_and_never_chosen
- **ported** with no name the card asks for one instead of promising an outcome (9320): web_cases_errors::the_name_is_asked_for_offered_and_never_chosen
- **ported** common kinds are OFFERED, with nothing preselected (9333): web_cases_errors::the_name_is_asked_for_offered_and_never_chosen

## Workspace: Reset calibration is honest and undoable (checkpoint 71) (workspace)

- **ported** warns before discarding traced data - naming what is actually lost (9367): web_cases_errors::reset_and_clear_ask_and_can_be_undone (seen failing)
- **ported** does NOT nag when there is nothing to lose (9378): web_cases_errors::reset_and_clear_ask_and_can_be_undone (seen failing)
- **ported** confirms before "Clear all points" wipes a series, and is undoable (9391): web_cases_errors::reset_and_clear_ask_and_can_be_undone (seen failing)
- **ported** is undoable - Ctrl+Z brings the data back (9406): web_cases_errors::reset_and_clear_ask_and_can_be_undone (seen failing)

## Workspace: capability gates (checkpoint 73) (workspace)

- **ported** does NOT offer Curve Fit on a Histogram - fitting bin corners is meaningless (9451): web_cases_errors::bins_have_a_slope_and_neither_a_fit_nor_a_geometry (seen failing)
- **ported** keeps Geometry XY-only - it rejects grouped datasets outright (9458): web_cases_analysis::bars_have_neither_a_fit_nor_a_geometry and web_cases_errors::bins_have_a_slope_and_neither_a_fit_nor_a_geometry (seen failing)
- **ported** measures a slope on a Histogram instead of demanding an XY chart (9471): web_cases_errors::bins_have_a_slope_and_neither_a_fit_nor_a_geometry (seen failing)

## series names are unique (checkpoint 75) (workspace)

- **ported** adding a series after renaming onto its number no longer collides (9503): web_cases_errors::names_are_one_of_a_kind_and_never_blank (seen failing)
- **ported** refuses a duplicate name, says why, and keeps the previous one (9515): web_cases_errors::names_are_one_of_a_kind_and_never_blank (seen failing)
- **ported** shows the reason live, at the keystroke that causes it (9531): web_cases_errors::names_are_one_of_a_kind_and_never_blank (seen failing)
- **ported** refuses a blank name (9544): web_cases_errors::names_are_one_of_a_kind_and_never_blank (seen failing)
- **ported** still accepts an ordinary rename, and exports it as the column header (9554): web_cases_errors::names_are_one_of_a_kind_and_never_blank (seen failing)

## Workspace: Trace Challenge (v1.2 game) (workspace)

- **ported** a Trace Challenge round is traced by hand: the automatic tools are greyed in place, and come back after the game (9577): web_cases_more::a_game_is_played_by_hand_and_the_tools_come_back_after_it (seen failing)
- **covered** plays a full game - pre-calibrated rounds, scoring, reveal, results, high score, then resets (9608): help::the_challenge_is_played_from_start_to_finish

## fold-out cards do not overflow sideways (workspace)

- **visual** the Image card fits its own content (9773): card.rs caps the height to the window and scrolls; card::tests::a_card_is_centered_on_its_button_and_stays_in_the_window

## OpenDocument export (workspace)

- **covered** writes a real .ods a spreadsheet application can sniff (9787): documents::every_export_format_is_written_from_the_menu; the order of the entries is compared by the engine goldens of ods_export

## spider charts (workspace)

- **ported** prefills the centre value and lets an axis go unnamed (9919): web_cases_circles::an_axis_can_stay_unnamed_and_their_number_follows_the_figure (seen failing)
- **ported** is offered in the graph-type dropdown, and starts at three axes (9944): web_cases_circles::an_axis_can_stay_unnamed_and_their_number_follows_the_figure (seen failing)
- **ported** grows and shrinks the calibration with the figure (9958): web_cases_circles::an_axis_can_stay_unnamed_and_their_number_follows_the_figure (seen failing)
- **ported** refuses to shrink below the three a spider needs (9971): web_cases_circles::an_axis_can_stay_unnamed_and_their_number_follows_the_figure (seen failing)
- **ported** undoes and redoes a change to the axis count (9976): web_cases_circles::an_axis_can_stay_unnamed_and_their_number_follows_the_figure (seen failing)
- **ported** calibrates, then captures one value per named axis (9996): web_cases_circles::the_bottom_bar_names_the_axis_and_counts_the_profile
- **ported** tells the user WHERE to aim, and calls a tuple by its own name (10017): web_cases_circles::the_bottom_bar_names_the_axis_and_counts_the_profile
- **visual** keeps the calibrated axis rays drawn on the figure after calibrating (10035): the rays are drawn, the next one live: overlays.rs
- **visual** draws the axis the cursor is filling as the live one, and follows it round (10046): the rays are drawn, the next one live: overlays.rs
- **ported** snaps a captured point onto its axis, and says so when the click was nearer another (10067): web_cases_circles::a_reading_off_its_axis_is_said_and_one_typed_slides_along_it (seen failing)
- **ported** types a value into a cell and slides that point along its own axis (10094): web_cases_circles::a_reading_off_its_axis_is_said_and_one_typed_slides_along_it (seen failing)
- **ported** lets a cell reach a point the canvas keeps inert, and the live ray follows it (10127): web_cases_circles::a_reading_off_its_axis_is_said_and_one_typed_slides_along_it (seen failing)
- **ported** offers Colour trace, the axis-aware mechanism, as the only automatic tool (10155): web_cases_circles::a_color_nowhere_on_the_figure_leaves_no_profile (seen failing)
- **covered** traces the bundled figure and recovers its published values (10175): extraction::colour_trace_on_a_spider_reads_each_axis_once
- **covered** gives the series the colour it was traced from (10221): extraction::colour_trace_on_a_spider_reads_each_axis_once
- **ported** renames an axis from the spreadsheet, and the whole app follows (10249): web_cases_circles::an_axis_is_renamed_in_the_table_and_everywhere (seen failing)
- **ported** says nothing matched instead of recording an empty profile (10289): web_cases_circles::a_color_nowhere_on_the_figure_leaves_no_profile (seen failing)
- **ported** says how far through the profile you are, and what you left behind (10307): web_cases_circles::the_bottom_bar_names_the_axis_and_counts_the_profile
- **ported** erases ONE reading, and the freed slot can be re-aimed from the table (10354): web_cases_circles::a_reading_off_its_axis_is_said_and_one_typed_slides_along_it (seen failing)
- **ported** exports EVERY series, each reading against its own axis (10393): web_cases_circles::every_series_is_exported_against_its_own_axes (seen failing)
- **ported** walks a five-axis figure end to end, card and canvas both tracking all five (10447): web_cases_circles::five_axes_each_keep_their_own_scale

## pie charts (v1.6) (workspace)

- **covered** is offered in the graph-type dropdown and asks for an outline, a total and a sweep (10493): calibration::a_round_pie and calibration::a_donut_with_its_own_total and calibration::a_tilted_pie
- **covered** reads ${name} back to the values it was drawn from (10513): calibration::a_round_pie and calibration::a_donut_with_its_own_total and calibration::a_tilted_pie

## closing the ring (workspace)

- **ported** offers the closing click ON THE FIGURE, and only once it is possible (10622): web_cases_circles::a_press_on_the_first_edge_closes_the_ring
- **ported** completes the last sector without opening another (10641): web_cases_circles::a_press_on_the_first_edge_closes_the_ring

## the exploded-slice control (workspace)

- **ported** is not offered before there is a pie to have slices of (10691): web_cases_circles::half_an_exploded_slice_is_let_go_and_brought_back_by_undo (seen failing)
- **visual** is on the FIGURE, in reach of the boundary being clicked (10698): the control stands on the figure and its words follow the clicks: figure_controls.rs
- **visual** folds out instructions that follow the three clicks (10715): the control stands on the figure and its words follow the clicks: figure_controls.rs
- **ported** cancels mid-capture, and puts the discarded edge back on undo (10746): web_cases_circles::half_an_exploded_slice_is_let_go_and_brought_back_by_undo (seen failing)

## Workspace: the F1 help card (workspace)

- **covered** opens on F1 and closes on Escape (10788): help::help_opens_from_its_button_and_from_f1_and_an_example_from_it
- **covered** opens from the Help card too - the route a first-time user can SEE (10800): help::help_opens_from_its_button_and_from_f1_and_an_example_from_it
- **visual** closes on a backdrop click but NOT on a click inside the card (10813): help.rs
- **visual** shows the workflow, the tools and their rail icons (10827): help.rs
- **visual** offers the manual without navigating the app away (10845): the manual opens in the browser of the desktop: help.rs

## heatmap capture (v2.2) (workspace)

- **covered** the heatmap Grid stage in rows: the size and Read cells on the Calibration heading, then Grid, Boundaries and Names (11104): heatmap::unequal_cells_between_two_value_axes
- **covered** the heatmap card in three states: Calibrate opens the Grid step, Read cells folds it to one line (11124): heatmap::unequal_cells_between_two_value_axes
- **covered** is offered in the graph-type picker, and starts its own eight-step walk (11181): calibration::every_graph_type_has_a_walk_here and heatmap::unequal_cells_between_two_value_axes: each value is confirmed with Enter
- **ported** DETECT re-reads, so the table never describes a grid that is gone (11205): web_cases_heatmap::a_boundary_added_or_dragged_after_reading_reads_the_cells_again (seen failing)
- **visual** the series entry does not count POINTS on a type whose record is CELLS (11244): the count is shown for the types that record points: series_panel.rs (`records_points`)
- **ported** a heatmap export is rounded as it says: positions by the axes, values and key by the colour key (role-play 2026-10-12) (11262): web_cases_heatmap::an_export_is_rounded_as_the_figure_can_be_read (seen failing)
- **visual** while every type whose record IS points still counts them (11285): the count is shown for the types that record points: series_panel.rs (`records_points`)
- **ported** a saved heatmap REOPENS with its grid and its cells (audit F7) (11294): web_cases_heatmap::a_saved_heatmap_reopens_with_its_grid_its_cells_and_the_person_s_own_value (seen failing)
- **covered** detects the grid and reads the matrix, matching the figure’s own values (11351): heatmap::unequal_cells_between_two_value_axes
- **ported** lets a divider be DRAGGED, and re-reads the cells it moved (11415): web_cases_heatmap::a_boundary_added_or_dragged_after_reading_reads_the_cells_again (seen failing)
- **ported** theme C: the Colour instrument reads a heatmap cell, and gives its VALUE too (11506): web_cases_heatmap::the_colour_ruler_gives_a_cell_s_value_and_only_the_colour_where_there_is_no_key (seen failing)
- **ported** theme C: the same instrument on a chart with NO key reports the colour, and says so (11549): web_cases_heatmap::the_colour_ruler_gives_a_cell_s_value_and_only_the_colour_where_there_is_no_key (seen failing)
- **ported** picking a cell does not MOVE the cell you picked (11570): web_cases_heatmap::picking_a_cell_moves_nothing_and_an_editor_left_alone_records_nothing (seen failing)
- **ported** a grid you LAID does not stop saying so when you read it (11596): web_cases_heatmap::undo_takes_back_the_reading_and_keeps_the_grid_and_a_laid_grid_says_so (seen failing)
- **ported** ADDS a boundary the detector missed, and removes one it invented (11621): web_cases_heatmap::a_boundary_added_or_dragged_after_reading_reads_the_cells_again (seen failing)
- **covered** gives a calibrated heatmap its grid straight away, and picks the handle that is CLICKED (11702): heatmap::a_value_axis_beside_a_category_axis_with_an_even_grid_and_moved_boundaries
- **covered** reads a heatmap's column names off the figure, onto its columns (11749): auto_axes::a_row_of_names_on_a_heatmap_is_read_from_a_box_round_it
- **ported** offers the reader only for the axis that can hold names (11807): web_cases_heatmap::names_go_into_the_table_and_the_export_and_only_a_named_axis_takes_them (seen failing)
- **ported** NAMES the columns, and the names travel into the export beside the bounds (11825): web_cases_heatmap::names_go_into_the_table_and_the_export_and_only_a_named_axis_takes_them (seen failing)
- **covered** puts the CELLS where every other type puts its record, not in the card (11923): heatmap::cells_are_picked_in_the_matrix_and_on_the_figure
- **ported** UNDO takes back the READ, not the whole grid - the two are separate steps (11958): web_cases_heatmap::undo_takes_back_the_reading_and_keeps_the_grid_and_a_laid_grid_says_so (seen failing)
- **ported** lets a CATEGORY name be edited in the table, on the band it belongs to (12007): web_cases_heatmap::names_go_into_the_table_and_the_export_and_only_a_named_axis_takes_them (seen failing)
- **covered** links the picked CELL between the figure and the results, both ways (12080): heatmap::cells_are_picked_in_the_matrix_and_on_the_figure
- **covered** lets a person correct a cell, and hands it back to the key on demand (12135): heatmap::a_cell_read_by_the_user_takes_its_place_on_the_key_and_gives_it_back
- **covered** P1 - drags the cell along the COLOUR KEY, the third axis’s own handle (12202): heatmap::the_key_s_own_marker_moves_the_picked_cell
- **ported** records NOTHING when an editor is opened and closed without typing (12263): web_cases_heatmap::picking_a_cell_moves_nothing_and_an_editor_left_alone_records_nothing (seen failing)
- **covered** B12 - calibrates from THREE corners, with no checkbox to find and tick (12287): heatmap::unequal_cells_between_two_value_axes
- **ported** says WHY Remove is unavailable at the floor, before it is pressed (12341): web_cases_heatmap::a_miss_is_reported_and_the_last_two_boundaries_stay (seen failing)
- **ported** a refused extraction tool says WHY on the button, not "Not available for this graph type" (12358): web_cases_heatmap::a_miss_is_reported_and_the_last_two_boundaries_stay (seen failing)
- **ported** P4 - a dragged boundary STAYS ON ITS AXIS, not where the mouse let go (12385): web_cases_heatmap::a_boundary_added_or_dragged_after_reading_reads_the_cells_again (seen failing)
- **ported** lets a MISTYPED calibration value be corrected without redoing the walk (12446): web_cases_heatmap::a_mistyped_count_is_corrected_on_the_card_without_the_walk_again (seen failing)
- **covered** B6 - selects a RANGE, a COLUMN and a ROW, the way the app selects points (12510): heatmap::cells_are_picked_in_the_matrix_and_on_the_figure
- **covered** lets ENTER walk a two-field step, without reaching for Tab (12551): calibration::every_graph_type_has_a_walk_here and heatmap::unequal_cells_between_two_value_axes: each value is confirmed with Enter
- **ported** still walks the same step with TAB, which was never the problem (12580): web_cases_heatmap::tab_goes_from_a_value_to_the_count_beside_it (seen failing)
- **ported** reports a miss instead of inventing boundaries (12594): web_cases_heatmap::a_miss_is_reported_and_the_last_two_boundaries_stay (seen failing)

## hiding every mark on the figure (workspace)

- **covered** takes every mark off the figure, and puts them all back (12660): canvas::hidden_marks_leave_a_figure_that_only_pans
- **ported** says which state it is in, on the button itself (12676): web_cases_heatmap::hidden_marks_grey_the_tools_that_need_them_and_nothing_moves_unseen (seen failing)
- **ported** greys the tools that cannot act, and each says why (12691): web_cases_heatmap::hidden_marks_grey_the_tools_that_need_them_and_nothing_moves_unseen (seen failing)
- **covered** places nothing when the figure is clicked while the marks are hidden (12709): canvas::hidden_marks_leave_a_figure_that_only_pans
- **covered** H hides and shows the marks from the keyboard (12729): canvas::hidden_marks_leave_a_figure_that_only_pans
- **ported** the arrow keys cannot move a point you cannot see (12743): web_cases_heatmap::hidden_marks_grey_the_tools_that_need_them_and_nothing_moves_unseen (seen failing)
- **covered** still lets you pan, because looking is the point (12753): canvas::hidden_marks_leave_a_figure_that_only_pans

## Workspace: Span chart capture (v2.5) (workspace)

- **ported** records a span from ONE drag, corner to opposite corner - the gesture the tips bar names (12795): web_cases_heatmap::a_span_has_an_error_at_each_end (seen failing)
- **ported** and neither end is a baseline, so nothing is ever unreadable here (12807): web_cases_heatmap::a_span_has_an_error_at_each_end (seen failing)
- **ported** carries error on EACH end, and each end’s error sits with its own value (12825): web_cases_heatmap::a_span_has_an_error_at_each_end (seen failing)

## Workspace: a stacked bar chart (workspace)

- **covered** typing a height records that height, and the segment above keeps its value (12881): sidebar::a_stacked_segment_is_typed_as_its_height_and_the_ones_above_ride_up

## Workspace: a contour line carries a level (v2.6) (workspace)

- **ported** C1 a typed level is kept per line, a word is refused at the field, and XY has no level at all (12932): web_cases_heatmap::a_level_is_kept_for_each_line (seen failing)

## Workspace: Find lines, first version (v2.6) (workspace)

- **covered** V12, V12a, V13: on a drawn PDF figure Find lines reads the drawing and says so; on a picture it reads pixels (13094): extraction_drawn::find_lines_reads_the_drawing_and_says_so
- **covered** V14: a drawn line with markers on it is listed under Places to check, naming the reader that takes the markers (13128): extraction_drawn::a_drawn_line_with_markers_on_it_is_listed_with_the_reader_that_takes_them
- **covered** V15: By colour, Scattered points, on a drawn figure places one point per marker, read from the drawing (13141): extraction_drawn::colour_trace_places_one_point_for_each_drawn_marker
- **covered** E1, E2: error bars in a series' colour are not read, never pass as data, and the screen says they are there (13157): extraction_drawn::drawn_error_bars_are_never_read_as_data_and_are_said_to_be_there
- **ported** V18: on a drawn bar chart, By colour reads each bar from its drawn rectangle, without asking the detector; a bar off the baseline is said by the bar table (13181): web_cases_lines::a_drawn_bar_chart_is_read_from_its_rectangles_and_a_bar_off_the_baseline_is_said (seen failing)
- **ported** Mark legend records the legend as a rectangle over the figure, and its corners move only while the card is open (13250): web_cases_lines::the_legend_s_corners_move_only_while_its_card_is_open
- **covered** Auto detect legend finds the legend of a picture and records it exactly as a marked one (13282): extraction_models::auto_detect_legend_finds_it_and_auto_extract_reads_each_entrys_bars
- **ported** Auto detect legend that finds nothing says so in the bottom bar, with the warning triangle (13300): web_cases_lines::a_figure_without_a_legend_says_that_none_was_found
- **covered** Auto-extract all series on a line chart in two colours: each legend line names its series, Find lines reads each into it, one Undo takes it all back (13331): extraction_drawn::auto_extract_on_two_colors_names_each_and_goes_back_in_one_undo
- **covered** Auto-extract all series, two solid series in ONE ink: the colour is read once into the first, and the second is not read, with the reason in Places to check (13351): extraction_drawn::auto_extract_on_two_solid_series_in_one_ink_reads_the_color_once
- **covered** Auto-extract all series pressed twice: a colour read as two lines comes back as the same two series, never a third (13361): extraction_drawn::auto_extract_on_two_solid_series_in_one_ink_reads_the_color_once
- **covered** Auto-extract all series after a Find lines press: the lines found before are replaced, and every line found now is named after its legend entry (13370): extraction_drawn::auto_extract_replaces_the_lines_found_before_it
- **ported** a series name refused on the Data extraction card is said on the card, where it was typed (13385): web_cases_lines::a_name_that_is_taken_is_refused_where_it_was_typed (seen failing)
- **covered** Auto-extract all series on a bar chart with no legend: its bars are read into Series 1 (13396): extraction::auto_extract_reads_a_bar_chart_with_no_legend_from_the_detectors_bars
- **covered** Auto-extract on a line chart with no legend: the curve is read into Series 1 with Find lines, and nothing is refused (13434): extraction::auto_extract_reads_a_line_chart_with_no_legend
- **covered** Auto-extract on markers with error bars asks for Find error bars, and its entry goes once Find error bars has recorded them (13465): extraction::find_error_bars_records_every_end_and_answers_auto_extracts_note and extraction::error_bars_are_found_and_a_cap_is_dragged_out_of_a_point
- **fixed** Find this line armed on one figure is put down when another is opened: no banner, and the card asks for the data area first (13507): web_cases_lines::a_gesture_armed_on_one_figure_is_put_down_when_another_is_opened (the armed pipette went along to the next figure)
- **covered** Colour trace on a bar picture with a colour that is not one says so at the press, before the detector answers (13523): extraction::a_colour_that_is_no_colour_is_refused_by_name
- **covered** Auto-extract all series on a bar chart: each legend entry’s bars are read into its own series (13536): extraction_models::auto_detect_legend_finds_it_and_auto_extract_reads_each_entrys_bars
- **covered** Auto-extract all series on base R's barplot: blue and sky blue bars in black outlines are both read (13556): extraction_models::blue_and_sky_blue_bars_in_black_outlines_are_both_read_and_so_are_their_error_bars
- **covered** Auto-extract all series on a picture: detected axes, detected legend, and the four blends read by name (13603): extraction::auto_extract_reads_four_colors_by_their_legend_in_one_undo_step and mcp::an_agent_detects_the_person_calibrates_and_the_agent_extracts (detected axes and legend, with the models)
- **covered** V30: zoomed past 100% on a drawn figure the view is redrawn sharp from the PDF; Find lines still reads the drawing (13636): paged::a_figure_drawn_in_its_pdf_says_so_and_is_read_from_its_drawing
- **visual** V30: a PNG zoomed in is never redrawn (13662): only a page of a document has a sharp layer: page_drawing.rs `sharp_part`
- **covered** V28: a series drawn twice shows under Places to check as lines lying on top of each other (13675): extraction_drawn::a_series_drawn_twice_is_listed_as_lines_lying_on_each_other
- **covered** L3 a coloured contour plot's colour key gives each found line its level (13686): extraction::a_colour_key_gives_each_line_found_its_level
- **ported** C3 a contour line clicked all the way round by hand closes on its own ink (13745): web_cases_lines::a_contour_line_clicked_all_the_way_round_closes_on_its_own_ink (seen failing)
- **covered** N4 a legend marked with the Legend card is left out of the lines found (13779): extraction::with_label_reading_off_no_label_is_read_and_the_legend_is_left_out_of_the_lines and extraction::the_find_lines_card_runs_and_lists_what_it_was_unsure_of; the Eraser and Select over several lines: web_cases_lines
- **covered** Auto-extract all series on the dash-coded figure: four series in one ink are told apart by their line style, each read into its own name and lying on its own curve (13975): extraction_models::four_dash_coded_series_are_read_by_name and extraction::auto_extract_tells_four_dashed_lines_in_one_ink_apart
- **covered** Auto-extract all series with the dotted line first in the legend: each series still gets its own name (the code review, 2026-11-05) (13985): extraction_models::the_dotted_line_first_in_the_legend_still_gets_its_own_name
- **covered** Auto-extract all series on the marker-coded scatter: three series in one ink are told apart by their markers, each read into its own name, on its own markers (14004): extraction_models::three_marker_coded_series_in_one_ink_are_read_by_name_and_again
- **covered** Find this line: a click on a curve adds that one line, a click off a line adds nothing, and the next click adds the next (role-play 2026-10-12) (14079): extraction::find_this_line_adds_only_the_line_clicked
- **ported** a whole found line is picked in one go: Select ▸ Whole series takes any line clicked, and a series name in the table header picks it and picks it off again (role-play 2026-10-12) (14135): web_cases_lines::a_whole_found_line_is_picked_by_its_heading_added_to_with_shift_and_deleted (seen failing)
- **covered** the ring in the lower right corner is always there, with no words, and runs only while a long operation does (14214): extraction::the_ring_fills_as_the_labels_are_read; its place in the corner: layout::in_a_narrow_window_the_bottom_bar_keeps_the_pager_clear_of_the_tip
- **covered** the ring fills as Find lines reads the contour labels, one share per label (14249): extraction::the_ring_fills_as_the_labels_are_read; its place in the corner: layout::in_a_narrow_window_the_bottom_bar_keeps_the_pager_clear_of_the_tip
- **ported** F1/F9/K1-K3 one press finds every contour line, says what it did, and a found line can be cut and joined again (14296): web_cases_lines::a_contour_line_found_is_cut_and_joined_again_and_levels_group_the_table; the labels offered: extraction::a_contours_labels_are_read_and_offered_and_the_unread_ones_listed (seen failing)

## Workspace: Settings (v2.7) (workspace)

- **visual** the Settings gear sits left of Help, so Help is the last thing at the right end of the top bar (David 2026-10-12) (14457): the gear stands left of Help: top_bar.rs
- **covered** S1/S2/S4/S5/S6 the gear lists every setting; a starting value applies at once, survives a restart, and Restore defaults puts it back (14464): help::settings_are_changed_kept_and_put_back and web_cases_lines::settings_start_the_tools_and_never_enter_a_project
- **ported** S3 a value out of range in the file starts at its default while the others keep theirs (14509): web_cases_lines::settings_start_the_tools_and_never_enter_a_project (seen failing)
- **ported** S7 Points per traced curve caps a By colour trace (14517): web_cases_lines::settings_start_the_tools_and_never_enter_a_project (seen failing)
- **ported** S10/S11/S12 Full precision and Decimal comma decide the export, say so in the Export menu, and never enter the project file (14548): web_cases_lines::settings_start_the_tools_and_never_enter_a_project (seen failing)
- **covered** S8 with Read contour labels off, Find lines reads and offers no label, and its card says so (14584): extraction::with_label_reading_off_no_label_is_read_and_the_legend_is_left_out_of_the_lines
- **covered** M1/M2/M3/M4/M5 turning agents on shows how to connect; a connected agent is named on screen, sees the figure and the state without moving the view, and Disconnect keeps it out (14654): mcp::turning_agents_on_shows_how_to_connect_and_disconnect_keeps_an_agent_out and mcp::an_agent_looks_without_moving_the_persons_view
- **covered** A15-A17, A5, A7: an agent captures, picks the type and detects the axes; the person checks and presses Calibrate; the agent finds the legend and auto-extracts every blend onto its own curve (14727): mcp::an_agent_detects_the_person_calibrates_and_the_agent_extracts
- **covered** A20-A24: with Agents may calibrate without me on, an agent extracts the figure with no person at all, and says the calibration was not checked by a person (14813): mcp::an_agent_extracts_a_figure_with_no_person_at_all
- **covered** A11: detect_axes where the button is greyed answers the button's reason and places nothing (14938): mcp::a_tool_the_card_greys_is_refused_in_the_cards_words
- **covered** A11: on a Line chart, the tools the card greys are refused in the hover's words, and get_state lists them with their reasons (14955): mcp::a_line_chart_greys_the_curve_tools_in_the_cards_words
- **covered** C1/C4/C5/C7/C8/C9: the agent's curve fit, geometry and measurements land in the cards, in the words the agent is told (14982): mcp::a_fit_a_geometry_and_a_measurement_land_in_the_cards_as_the_agent_is_told
- **covered** P1/P2/P5/P6/P11: the agent's marks show numbered in magenta, stay on their pixel through a zoom and a pan, the strip gives its sentences, and view_figure shows them too (15088): mcp::what_the_agent_points_at_shows_numbered_until_the_person_takes_it_down
- **covered** P3/P4/P7/P9/P11: a key press or a click takes the agent's marks down and the agent is told; a new call replaces them; a refused call shows nothing (15144): mcp::what_the_agent_points_at_shows_numbered_until_the_person_takes_it_down
- **covered** A12: on a drawn scatter, the agent's colour_trace reads the markers from the drawing, as the card's does (V15) (15216): mcp::a_drawn_scatter_is_read_from_its_drawing
- **covered** A12: on a drawn line chart with a legend, the agent's auto_extract reads the drawing, as the card's does (15228): mcp::a_drawn_line_chart_is_read_from_its_drawing
- **ported** A18: where detection fixes no calibration point, detect_axes gives the card's sentence, places nothing, and says the user calibrates by hand (15247): mcp::an_axis_detection_that_finds_less_than_all_names_what_is_left_to_the_person
- **ported** A9: fill_region fills the curve under a pixel into the series named, read as the card reads it, and one undo takes it back (15269): mcp::a_region_is_filled_onto_its_curve_and_one_undo_takes_it_back
- **ported** A17: where detection fixes only some points, detect_axes names the ones it did not place (15309): mcp::an_axis_detection_that_finds_less_than_all_names_what_is_left_to_the_person
- **ported** V21: an agent hears what the figure is, in the card's words, and its find_lines reads the drawing as the user's does (15323): mcp::guide_points_laid_by_an_agent_draw_the_curve_and_a_drawing_answers_find_lines
- **ported** M6-M11 an agent opens a figure from the chosen folder, waits while the person calibrates, then places, finds, corrects, undoes and exports - each step on screen and one Undo entry (15391): mcp::a_persons_own_change_is_never_undone_by_the_agent and mcp::an_agent_extracts_a_figure_with_no_person_at_all; guide points: mcp::guide_points_laid_by_an_agent_draw_the_curve_and_a_drawing_answers_find_lines
- **covered** M14 R1-R10 in rounds the agent waits after its round; Approve, Undo this round, Continue automatically and Pause answer it from the strip (15538): mcp::a_round_waits_for_the_person_who_approves_undoes_or_pauses
- **ported** M6 a PDF opens on the page the agent asks for, and the answer says which page of how many (15619): mcp::a_document_opens_at_the_page_the_agent_asks_for

## the graph type suggestion (v2.7) (workspace)

- **covered** given a bar chart opened, without Capture, the graph type switches to Bar and the Bar card is green with "Suggested" (15722): paged::the_classifiers_suggest_a_graph_type_for_what_is_opened
- **covered** given the user then picks another type, Capture does not switch it back; the suggestion stays green (15734): paged::the_classifiers_suggest_a_graph_type_for_what_is_opened
- **ported** given a figure of a type the classifier cannot name (a spider chart), no card is green and the type stays (15744): web_cases_more::a_new_picture_brings_its_own_suggestion_and_a_spider_chart_none (seen failing)
- **ported** given a suggested type and a new image opened, its own suggestion replaces it at once (15750): web_cases_more::a_new_picture_brings_its_own_suggestion_and_a_spider_chart_none (seen failing)
- **covered** given a captured figure, the suggestion is asked again for the figure as captured (15768): paged::the_classifiers_suggest_a_graph_type_for_what_is_opened

## the Eraser (v2.7) (workspace)

- **ported** given points selected and the Eraser picked, nothing is erased and the tips bar says a click on a selected point erases the whole selection (15801): web_cases_lines::the_eraser_on_a_selected_point_takes_the_selection_and_on_another_only_that_one (seen failing)
- **ported** given that, a click on a selected point erases every selected point, and one Undo brings them all back (15808): web_cases_lines::the_eraser_on_a_selected_point_takes_the_selection_and_on_another_only_that_one (seen failing)
- **ported** given that, a click on a point that is not selected erases only it, and the selection stays (Del then deletes it) (15817): web_cases_lines::the_eraser_on_a_selected_point_takes_the_selection_and_on_another_only_that_one (seen failing)
- **ported** given the Eraser picked with nothing selected, a click off every point and a box over nothing erase nothing (15826): web_cases_lines::the_eraser_over_nothing_takes_nothing_and_over_a_bar_s_top_the_bar (seen failing)
- **ported** given a bar chart and a box dragged with the Eraser over one bar's top, that bar is gone and the other stays (15834): web_cases_lines::the_eraser_over_nothing_takes_nothing_and_over_a_bar_s_top_the_bar (seen failing)

## a press on an icon counts however the screen changes under it (workspace)

- **ported** given the Bar card pressed on its icon, a redraw before the release, the release picks Bar and closes the menu (15861): web_cases_lines::a_press_held_while_the_screen_changes_still_counts

## closing a card (v2.7) (workspace)

- **ported** given the Legend card, then Data extraction, a click on Data extraction's rail icon closes it and opens no other card (15879): web_cases_lines::a_card_is_closed_by_its_own_icon_and_opens_no_other

## ui/electron-main.cjs (production entry point) (electronMain)

- **n/a** loads the built dist with the production title, no devtools, and the right menu for the platform (59): Electron: page title, developer tools, native menu
- **covered** runs a full calibration + point-placement flow through the production preload/IPC wiring (95): calibration::an_xy_figure_from_its_own_prompts: there is one program, no preload or IPC
- **covered** the zoom accelerators change the canvas view state (Ctrl +/-/0/1) (194): documents::a_project_opens_through_its_button_and_saves_through_its_key and web_cases_keys::undo_and_redo_go_step_by_step_through_points_calibration_series_and_names; the other keys are one table, keys.rs
- **covered** Ctrl+S reaches Workspace.tsx's saveProject handler (234): documents::a_project_opens_through_its_button_and_saves_through_its_key and web_cases_keys::undo_and_redo_go_step_by_step_through_points_calibration_series_and_names; the other keys are one table, keys.rs
- **covered** Ctrl+Shift+O / Ctrl+Shift+S reach the same handlers as their top-bar buttons (249): documents::a_project_opens_through_its_button_and_saves_through_its_key and web_cases_keys::undo_and_redo_go_step_by_step_through_points_calibration_series_and_names; the other keys are one table, keys.rs
- **covered** Ctrl+Z / Ctrl+Shift+Z actually reach undo()/redo() (checkpoint 38) (287): documents::a_project_opens_through_its_button_and_saves_through_its_key and web_cases_keys::undo_and_redo_go_step_by_step_through_points_calibration_series_and_names; the other keys are one table, keys.rs

## ui/electron-main.cjs - a foreign digitizer's .tar, imported through Open Project (checkpoint 88; unified v1.4) (electronMain)

- **covered** imports a figure from a real .tar through the production IPC + picker (370): documents::every_project_the_typescript_reads_saves_as_the_typescript_saves_it

## ui/electron-main.cjs - a DIFFERENT digitizer's project, through the SAME door (electronMain)

- **covered** raises the same figure picker, and imports the figure chosen (458): documents::another_programs_project_is_chosen_from_when_it_holds_several_figures

## ui/electron-main.cjs - the first button on a clean open (electronMain)

- **covered** pressing Open Image on an empty canvas says nothing in red (513): documents::a_canceled_dialog_changes_nothing

## OCR: reading category names off the figure (ocrLabels)

- **covered** turns one drag round the labels into six named categories (54): auto_axes::an_armed_label_box_is_put_down_by_its_own_button_and_a_failed_one_says_why and auto_axes::a_row_of_names_on_a_heatmap_is_read_from_a_box_round_it

## the packaged app is complete (packagedApp)

- **n/a** renders a PDF page, with pdfjs-dist no longer in the package (83): what the Electron package leaves out or carries (pdfjs, exceljs, wasm builds, worker files, languages). The Rust package holds one program and the models; each of these features is walked in the program itself
- **n/a** writes an XLSX, with exceljs no longer in the package (94): what the Electron package leaves out or carries (pdfjs, exceljs, wasm builds, worker files, languages). The Rust package holds one program and the models; each of these features is walked in the program itself
- **n/a** reads a category label, from a tree with one wasm build and no Tesseract files (152): what the Electron package leaves out or carries (pdfjs, exceljs, wasm builds, worker files, languages). The Rust package holds one program and the models; each of these features is walked in the program itself
- **n/a** suggests a graph type, with both classifier models and Docling's licence in the package (v2.7) (174): what the Electron package leaves out or carries (pdfjs, exceljs, wasm builds, worker files, languages). The Rust package holds one program and the models; each of these features is walked in the program itself
- **n/a** finds a chart's plot area and tick labels with RF-DETR, its model in the package and ChartDete's pack not (v2.7) (189): what the Electron package leaves out or carries (pdfjs, exceljs, wasm builds, worker files, languages). The Rust package holds one program and the models; each of these features is walked in the program itself
- **n/a** runs the detector on the native runtime, its library in the package and the CUDA providers not (v2.9) (207): what the Electron package leaves out or carries (pdfjs, exceljs, wasm builds, worker files, languages). The Rust package holds one program and the models; each of these features is walked in the program itself
- **n/a** sees each bar of a hatched figure whole, with the detector in the package (v2.7) (223): what the Electron package leaves out or carries (pdfjs, exceljs, wasm builds, worker files, languages). The Rust package holds one program and the models; each of these features is walked in the program itself
- **n/a** finds lines, with the Find lines worker inlined into the packaged page (237): what the Electron package leaves out or carries (pdfjs, exceljs, wasm builds, worker files, languages). The Rust package holds one program and the models; each of these features is walked in the program itself
- **n/a** serves agents over MCP, from the main-process file the package ships (v2.7) (291): what the Electron package leaves out or carries (pdfjs, exceljs, wasm builds, worker files, languages). The Rust package holds one program and the models; each of these features is walked in the program itself
- **n/a** leaves no language data in the install directory (341): what the Electron package leaves out or carries (pdfjs, exceljs, wasm builds, worker files, languages). The Rust package holds one program and the models; each of these features is walked in the program itself

## spider screenshot harness (spiderShot)

- **n/a** opens the spider example, calibrates it and starts capturing (53): takes pictures for the website and the guide; no expectation of the app beyond the cases above

## swatch hold-back offer shot (swatchOfferShot)

- **n/a** shot (42): takes pictures for the website and the guide; no expectation of the app beyond the cases above

## crowded shot (crowdedShot)

- **n/a** shot (27): takes pictures for the website and the guide; no expectation of the app beyond the cases above

## website gallery shots (websiteShots)

- **n/a** ${card.name} - ${card.claim} (555): takes pictures for the website and the guide; no expectation of the app beyond the cases above

## user guide figures (websiteShots)

- **n/a** quick start: the stress-strain curve, detected, calibrated and auto-extracted (679): takes pictures for the website and the guide; no expectation of the app beyond the cases above
- **n/a** auto-extract: four series in one ink, told apart by their line style (689): takes pictures for the website and the guide; no expectation of the app beyond the cases above
- **n/a** hero: four blends in four colours, legend detected and every series read, nothing to check (702): takes pictures for the website and the guide; no expectation of the app beyond the cases above
- **n/a** grouped bars: categories detected, names offered and used, every series read (714): takes pictures for the website and the guide; no expectation of the app beyond the cases above
- **n/a** hatched bars: whole bars from the detector, no legend (729): takes pictures for the website and the guide; no expectation of the app beyond the cases above

## an agent at work (websiteShots)

- **n/a** the modulus figure: the agent detects, the person calibrates, a round waits, the agent points (764): takes pictures for the website and the guide; no expectation of the app beyond the cases above
