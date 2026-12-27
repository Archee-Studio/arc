# On the drawing

| Term | Vietnamese | People say | What it is | Settle first | In Arc |
| --- | --- | --- | --- | --- | --- |
| assembly drawing | bản vẽ lắp | picture of everything together; whole machine drawing | a drawing of the parts put together, with a parts list | views, balloons, fits, main sizes | sheet |
| detail drawing | bản vẽ chi tiết | drawing of one part; what the workshop needs to make it | a drawing that fully defines one part | sizes, tolerances, material, roughness | sheet |
| sheet set | bộ bản vẽ | many sheets in one file, numbered sheet 1 of N | drawings issued together | `arc render FILE --part a,b --to dxf,pdf -o set.dxf` | sheet |
| section view | hình cắt | show me the inside; cut it open to see inside; slice through the middle; show the inside; what is inside | a view of a part as if cut by a plane | where to cut, what to show | section |
| detail view | hình trích | zoom in on a small spot; magnified circle | a larger view of a small area | place, scale | guide |
| auxiliary view | hình chiếu phụ | true shape of the sloped face; look straight at the slanted side; view along the arrow; view A | a view square to a sloped face, so it shows its true size | which face, in line or turned upright | aux |
| isometric view | hình chiếu trục đo | 3D looking picture; view from the corner | a picture view with three axes at equal angles | direction | iso |
| third view | hình chiếu thứ ba | I have front and top, draw the side; missing view | a view worked out from two given views | projection method, given views | guide |
| balloon | số vị trí chi tiết | BALLOON; part reference; numbers in circles with lines; numbering the parts | a number on an assembly that points to the parts list | order, parts list | parts |
| bill of materials | bảng kê chi tiết | BOM; parts list; shopping list of parts; table of pieces | the list of parts with count, material and standard | level of detail, columns | parts |
| title block | khung tên | box in the corner with the name; table at the bottom | the table that names the drawing, scale and owner | company form, standard | title |
| exploded view | hình khai triển | parts floating apart; show how it goes together | a view with the parts pulled apart along their joins | order, direction | move |
| centre line | đường tâm | CENTERLINE; long dash dot line; line through the middle | a line that marks an axis or symmetry | which features | axis |
| flat pattern | hình trải phẳng | unfold the box; shape before bending | the outline of a sheet part before it is bent | thickness, bend radius | extrude |
| design report | thuyết minh | DOSSIER; calculation report; write up the calculations; the book that goes with the drawings | the text that defends a design: what was asked, each sum, each check, each choice | who reads it, language, own words in `job.md` | guide |
