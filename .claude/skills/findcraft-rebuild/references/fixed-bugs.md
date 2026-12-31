# Fixed bugs that must not return

Each of them happened during development or was found in tests. "Check" names a test or step; all tests run in `accept.py`.

## Freezing and slowing down

1. **Window freezes while sorting (14.2 s measured, "Not responding").**
   Cause: the window sorted by itself, in the same rayon pool that the content search kept busy.
   Solution: sort in a thread of its own with its own pool (`pool::sort`); the window only takes the finished result (`resort`/`sorted`).
   Check: `table_shows_whole_paths` blocks the sorting pool and demands further frames; stress test.
2. **A new search freezes while the old one still reads large files (16.7 s).**
   Cause: the new search held the read lock of the index and waited for the busy pool; scan and window waited for the lock.
   Solution: a pool per search. While the index grows, steps of 5,000 in the search's own thread; never wait for other threads while holding the lock.
   Check: stress test "type" and "restart".
3. **The window does not get the read lock because the scan writes thousands of times.**
   Solution: collect folders and add them together at most every 25 ms (`Shared::flush`), the very first at once. Check: stress test "watch".
4. **Sorting holds up the scan with a long read lock.** Copy the keys in steps of 2,000 and release the lock in between.
5. **Other programs stutter, system-wide shortcuts such as Print Screen do not react.** Worker threads below normal priority, at most half of the cores.
   Only while a lock is held use normal priority, or the window waits for a slowed thread.
6. **Small portions slow down the content search**, since each waits for its slowest file. Collect files and read up to 20,000 in one go.
7. **Window waits for a sleeping disk or lost network drive.** Check folders in a thread; the window waits at most 30 ms.
8. **Preview of large or slow files blocks.** Read in a thread, at most 64 KB, 500 lines, 400 characters per line.
9. **Freeing large hit lists and indexes stutters.** `discard()` frees them in another thread.
10. **Loading the index at start blocks.** Own thread; the live search waits for it.

## Window

11. **Preview jumps back to its old or largest height after dragging.**
    Cause: egui takes the height of the content as the new panel height; "There are more matches." made it grow.
    Solution: fixed frame for the content (`preview_panel`: allocate, `new_child`, clip). Check: `dragged_height_stays_whatever_the_content`.
12. **Preview shows few lines and leaves space below.** `max_height(room)`, `min_scrolled_height(0)`, `interact_size.y = 17` equal to the row height.
13. **Long folder names push the date out of the window.** The folder column gets only the rest; dragged wider, the table scrolls sideways. Check: `table_shows_whole_paths`.
14. **Folder column jumps when grabbed or cannot shrink.** Add only `drag_delta`, use `Column::exact`. Check: `folder_edge_drags_and_fits`.
15. **Crash in a narrow window** because a minimum exceeded its maximum. Keep the limits `.max(120.0)` and `.max(51.0)`.
16. **Alt+C/W/R types the letter into the field.** Windows also sends it as text; remove that event.
17. **List flickers when the refreshed index is ready.** Collect hidden (`quiet`), swap after sorting, keep the selection by path.
18. **Selection moves to other files after sorting.** Never reorder `hits`, only `view`; map selections through the hit number.
19. **Window reaches outside the display.** `fit.rs`. Check: `fits_typical_displays`, `comes_back_inside`.
20. **Search fields end at different places.** No buttons behind the fields; all end at the right edge.
21. **Double-click opens the file although the preview is closed.** First bring back the preview.
44. **It is not clear where a search field begins.** The Arctic theme had the name inside the frame and put "Search in" beside another field without drive buttons. One arrangement for all themes: label, then field, "Search in" with its drives in an own line. Check: `labels_in_front_and_drives_in_an_own_line`.
45. **A pasted search finds nothing.** Copied text ends with a line break that got into the field unseen. Check: `fields_copy_and_paste`.
46. **`*.jpg, *.txt` finds nothing.** A comma separates like `;`, except in `size:>1,5MB`, `ext:c,h` and quotes. "Exclude" on a file type with a separator in it (`.a,b`) writes it in quotes. Check: `wildcards_and_words`, `excluded_files`, `roots`.

## Search

22. **Unfinished input shows errors while typing** (`(`, `a OR`, `size:`). It must be valid. Check: `logic`.
23. **`Copy (2).txt` and `C++` are read as expressions.** `(` only at the start of a word, `)` only with an open bracket, text is escaped. Check: `wildcards_and_words`.
24. **`*.c;*.h size:>1MB` filters only `*.h`.** `;` binds tighter than "and". Check: `logic`.
25. **Umlauts in old Windows files are not found.** Second try with windows-1252, only for non-ASCII text. Check: `contents`.
26. **`D:\a` also matches `D:\ab`.** Compare at the folder border. Check: `scope_is_a_folder_not_a_prefix`.
27. **ZIP listed twice** when archive and contents match. Check: `inside_zip`.
28. **A damaged PDF ends the program.** `catch_unwind`, silent panic hook, count as unreadable. Therefore **no** `panic = "abort"`. Check: `search_and_read`.
29. **Excel: reference numbers are found as text.** Skip cells with `t="s"` and formulas. Check: `tags_become_text`, `documents`.
30. **Cloud files are downloaded.** Look at the attributes OFFLINE/RECALL, never read, only count.
31. **Endless loop through links.** List symlinks and junctions, do not enter them.
32. **Hits missing at the end.** Always read `done` first, then empty the index or channel.
33. **Truncated index file.** Write a temporary file, then rename; check everything when loading. Check: `index_survives_saving`.
34. **Midnight does not exist on the day of a clock change.** Take the first valid hour (`stamp`).

## Publishing

35. **User folder inside the programs** (`C:\Users\<name>\.cargo\…`, 544 times). Build with `--remap-path-prefix`, then run `tools/check_private.py`. Check: step "no user folder".
36. **Updater finds nothing** because it asks a private or missing repository. It must be public and correct in the code.
37. **A damaged download is installed.** Only with the SHA-256 of the release, otherwise discard.
38. **README pictures show own settings or a tooltip of the real mouse.** With `--shot` use default settings, save nothing, drop mouse events.
39. **A renamed program overwrites the original.** New AppId, own registry, settings and temp names (`rebuild.py` does this).
40. **Testing the setup seems to hang.** `Start-Process -Wait` also waits for the started program; use `WaitForExit`.

## MCP server

41. **Wrong argument names or types are silently ignored and the AI trusts the answer.** Check against the schema and return an error. Check: `protocol`.
42. **A panic in a tool ends the server.** `catch_unwind` around every tool call.
43. **Hits outlive their time limit or fill the memory.** Cut lines per hit at once, stop at `timeout_seconds` and say `complete: false`.
