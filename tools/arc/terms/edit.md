# Changing a drawing

| Term | Vietnamese | People say | What it is | Settle first | In Arc |
| --- | --- | --- | --- | --- | --- |
| construction line | đường dóng | XLINE; RAY; helper line that never ends; line to carry an edge to the next view; guide line; đường phụ trợ | an endless thin line to line things up, never printed | direction, through which point | xline |
| mitre line | đường xiên 45 | XLINE 45; the 45 degree line; carry depth from the top view to the side view; mitre | a 45 degree line that turns depth in one view into width in another | which two views, projection method | mitre |
| polyline | đa tuyến | PLINE; lines joined as one; one path with many corners | lines and arcs that are one object | open or closed, width | change |
| smooth curve | đường cong trơn | SPLINE; free curve; curvy line through points | a curve with no single radius | points it passes, direction at both ends | change |
| fit point | điểm đi qua | the curve must go through here; drag the curve by its dots | a point that a smooth curve passes through exactly | places, tolerance | change |
| control point | điểm điều khiển | the dots beside the curve that pull it | a point that pulls a smooth curve without lying on it | places, weight | change |
| blend curve | nối mượt | BLEND; smooth join between two ends; no kink where they meet | a curve that joins two open ends with the same direction, or the same bending too | which ends, tangent or equal curvature | change |
| mirror image | đối xứng gương | MIRROR; same on the other side; flip it over; lấy đối xứng; lật hình | a copy turned over about a line | mirror line, keep the first or not, text stays readable | copy |
| offset curve | đường song song cách đều | OFFSET; same shape but 5 mm outside; line next to it at an equal distance; parallel copy; nét song song | a copy at one distance all along | distance, which side | copy |
| trim | cắt xén | TRIM; cut off what sticks out; remove the line past the crossing; xén bớt; tỉa nét thừa | taking away an object up to where another crosses it | cutting edges, side to keep | cut |
| extend | kéo dài đến biên | EXTEND; make the line reach the other one; kéo dài nét; kéo dài tới | lengthening an object until it meets another | which edge it must reach | extend |
| corner round | bo góc | FILLET; round the corner of a drawing; bo tròn | an arc of one radius that touches both sides; take it when a tool, a casting or stress sets the radius | radius, trim the sides or not | corner |
| corner cut | vát góc | CHAMFER; cut the corner of a drawing; vát cạnh | a straight cut across a corner | both lengths, or length and angle | corner |
| stretch | kéo giãn | STRETCH; make it 20 longer; pull one end and keep the rest; longer but keep the holes; co giãn | moving one end while the lines across follow | what moves, what stays, sizes that follow | stretch |
| break point | điểm ngắt | BREAK; cut a line in two; leave a gap in the line; BREAKATPOINT; break at point; ngắt nét; cắt đoạn | a place where one object is split, or a piece between two points goes away | one point or two, what each piece becomes | cut |
| fence selection | chọn theo đường cắt ngang | FENCE; everything this line crosses; trim many lines at once; hàng rào chọn | choosing all objects that a path touches | the path, the side to keep | across |
| crossing window | cửa sổ chọn cắt ngang | select all in this box; everything in that area; CROSSING; WINDOW; chọn bằng khung | choosing what lies in an area or touches it | the area, inside only or touching too | touching |
| array | sao chép theo dãy | ARRAY; repeat it in a row; copies round a circle | equal copies in rows, round a centre or along a path | count, distance or angle | copy c |
| match properties | sao chép thuộc tính | MATCHPROP; make it look like that one; same colour and line type | giving one object the layer and look of another | which object is the pattern | change |
| layer | lớp | LAYER; hide all the sizes; colour by kind of line | a named group of objects that shares colour, width and line type | names, what prints | change |
| block | khối | BLOCK; INSERT; one symbol used many times | a named group drawn once and placed many times | base point, the texts that differ | change |
| parametric constraint | ràng buộc hình học | keep them equal; must stay in line; LM and PQ must be the same; keep it centred | a relation between shapes that stays true when a size changes | which is the driving size, which follow | check |
| rectangle | hình chữ nhật | RECTANG; box shape; four corners | a closed shape with four square corners | width, height, from a corner or the middle | extrude |
| regular polygon | đa giác đều | POLYGON; hexagon; six equal sides | a closed shape with equal sides and angles | number of sides, size across flats or corners | extrude |
| ellipse | hình elip | ELLIPSE; oval; squashed circle | a closed curve with a long and a short axis | both axes, which way it leans | outline |
| geometric constraint | ràng buộc vị trí | GCCOINCIDENT; GCTANGENT; GCSYMMETRIC; make them touch; keep them parallel | a rule on how two shapes sit, such as touching, parallel or of one centre | which shape stays, which one moves | join |
| rotate and scale | xoay và phóng | ROTATE; SCALE; turn it 30 degrees; make it twice as big | turning or resizing drawn objects about one point | base point, angle or factor, whether sizes follow | change |
| quick select | chọn nhanh | QSELECT; pick all red lines; every circle of one size | choosing every object that shares a layer, type or size | what they share | where |
| find and replace text | tìm và thay chữ | FIND; change a word everywhere | changing the same words in many places at once | old words, new words, which layers | text |
| plot | in bản vẽ | PLOT; print to PDF; print black and white | putting the sheet on paper or in a PDF at its scale | paper size, scale | guide |
