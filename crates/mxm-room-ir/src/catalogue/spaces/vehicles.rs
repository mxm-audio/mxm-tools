use super::*;

/// One level of a [`body`]: the rectangle `x` × `y` at height `z`.
#[derive(Clone, Copy)]
struct Level {
    z: f64,
    x: (f64, f64),
    y: (f64, f64),
}

const fn level(z: f64, x: (f64, f64), y: (f64, f64)) -> Level {
    Level { z, x, y }
}

/// A vehicle's body: rectangles stacked in z, each joined to the next by four trapezoids, so a
/// windscreen can rake, side glass lean in, a roof crown and a floor step up to a podium. Each
/// trapezoid is planar because its top and bottom edges are parallel (both along x, or both along
/// y). `bands[k]` gives the material indices of the faces between levels `k` and `k + 1`, in the
/// order front (low x), rear (high x), left (low y), right (high y); then the floor and the roof.
fn body(
    levels: &[Level],
    bands: &[[usize; 4]],
    (floor, roof): (usize, usize),
    materials: Vec<Material>,
) -> Result<Room, Error> {
    if levels.len() < 2 || bands.len() + 1 != levels.len() {
        return Err(Error::InvalidGeometry(
            "a body needs two or more levels and one band between each pair".into(),
        ));
    }
    // Plan corners counter-clockwise from above: the edges run left (y low), rear, right, front.
    let corners = |l: &Level| {
        [
            v(l.x.0, l.y.0, l.z),
            v(l.x.1, l.y.0, l.z),
            v(l.x.1, l.y.1, l.z),
            v(l.x.0, l.y.1, l.z),
        ]
    };
    let top = corners(&levels[levels.len() - 1]);
    let mut faces = vec![
        (corners(&levels[0]).to_vec(), floor),
        (top.iter().rev().copied().collect(), roof),
    ];
    for (pair, band) in levels.windows(2).zip(bands) {
        let (lo, hi) = (corners(&pair[0]), corners(&pair[1]));
        for (edge, slot) in [(0, 2), (1, 1), (2, 3), (3, 0)] {
            let (a, b) = (edge, (edge + 1) % 4);
            faces.push((vec![lo[a], hi[a], hi[b], lo[b]], band[slot]));
        }
    }
    Room::new(faces, materials)
}

/// The section of a seat facing −x whose back reclines: the cushion from `front` to the back's
/// foot at `back.0`, the back's face leaning to `back.1` at its top, `thick` deep; heights as
/// [`seat_facing_minus_x`]'s. Car, coach and bus seats recline; a pew's back stands upright.
fn raked_seat(
    front: f64,
    back: (f64, f64),
    thick: f64,
    (under, cushion, top): (f64, f64, f64),
) -> Vec<(f64, f64)> {
    vec![
        (front, under),
        (back.0 + thick, under),
        (back.1 + thick, top),
        (back.1, top),
        (back.0, cushion),
        (front, cushion),
    ]
}

/// A seat's blend: `row`, a per-floor-area seating row, over `seated` m² of the seat's faces (the
/// seating it stands for, seen from above), the hard row over the rest, so the seat is counted
/// once. `section` is swept `width` along y.
fn seat_blend(
    label: &str,
    row: m::Row,
    depth: f64,
    section: &[(f64, f64)],
    width: f64,
    seated: f64,
) -> Result<Material, Error> {
    let n = section.len();
    let edge = |i: usize| (section[i], section[(i + 1) % n]);
    let perimeter: f64 = (0..n)
        .map(|i| {
            let (a, b) = edge(i);
            (b.0 - a.0).hypot(b.1 - a.1)
        })
        .sum();
    let area = 0.5
        * (0..n)
            .map(|i| {
                let (a, b) = edge(i);
                a.0 * b.1 - b.0 * a.1
            })
            .sum::<f64>()
            .abs();
    let share = seated / (perimeter * width + 2.0 * area);
    surface(
        label,
        &[part(row, share, depth), part(m::HARD, 1.0 - share, 0.0)],
    )
}

/// The x extent of a section.
fn x_extent(section: &[(f64, f64)]) -> f64 {
    let (lo, hi) = section
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p.0), hi.max(p.0))
        });
    hi - lo
}

/// A thin plate in (x, z) around `centre`, `half` along the unit direction `along` either way and
/// `thick` across it, swept along `y`: a steering wheel's rim, spokes and boss.
fn plate(
    centre: (f64, f64),
    along: (f64, f64),
    (half, thick): (f64, f64),
    y: (f64, f64),
    material: &Material,
) -> Prism {
    let (u, n) = (
        (half * along.0, half * along.1),
        (0.5 * thick * along.1, -0.5 * thick * along.0),
    );
    let at = |a: f64, b: f64| (centre.0 + a * u.0 + b * n.0, centre.1 + a * u.1 + b * n.1);
    Prism {
        section: vec![at(-1.0, -1.0), at(-1.0, 1.0), at(1.0, 1.0), at(1.0, -1.0)],
        y,
        material: material.clone(),
    }
}

pub fn car_cabin() -> Result<Space, Error> {
    // No car-interior absorption was found (research page §8.1, gap 2). The trim is blends of
    // generic rows whose fractions follow the two measured cabins' decay shape: long at 125 Hz,
    // under 0.1 s from 1 kHz.
    // Moulded carpet lies on a felt or foam underlay: the carpet-on-foam row. The headliner is
    // fabric on a fibre substrate over an air gap: the glass wool row.
    let carpet = surface("floor and footwells", &[part(m::CARPET_ON_PAD, 1.0, 0.02)])?;
    let dash = surface("dashboard", &[part(m::HARD, 1.0, 0.05)])?;
    // The panes curve about 5 cm across their width: depth for the scattering rule.
    let glass = surface("windscreen and rear window", &[part(m::TILE, 1.0, 0.05)])?;
    let doors = surface(
        "door cards and trim",
        &[
            part(m::HARD, 0.3, 0.08),
            part(m::CARPET, 0.4, 0.02),
            part(m::CARPET_ON_PAD, 0.3, 0.05),
        ],
    )?;
    let side_glass = surface(
        "side glass and pillars",
        &[part(m::TILE, 0.7, 0.05), part(m::CARPET_ON_PAD, 0.3, 0.0)],
    )?;
    let headliner = surface("headliner", &[part(m::GLASS_WOOL, 1.0, 0.02)])?;
    let bulkhead = surface(
        "back of the bench and boot trim",
        &[part(m::CARPET, 1.0, 0.0)],
    )?;
    let shelf = surface("parcel shelf", &[part(m::CARPET, 1.0, 0.02)])?;
    // A mid-size saloon's side section and cross-section, 1.48 m wide at the shoulder: the toe board
    // and the dashboard ahead, the windscreen raked at 27° from (0.20, 0.83) to the roof's header,
    // the side glass leaning in 0.13 m above the belt line at 0.86 m, a roof crowned 6 cm, the rear
    // window raked at 33° down to the parcel shelf and the rear bulkhead behind the bench.
    let w = 1.48;
    let ws = |z: f64| 0.20 + 2.0 * (z - 0.83);
    let rw = |z: f64| 2.72 - 1.55 * (z - 0.86);
    let full = (0.0, w);
    let levels = [
        level(0.0, (0.25, 2.45), full),
        level(0.30, (0.0, 2.45), full),
        level(0.50, (0.0, 2.45), full),
        level(0.60, (0.55, 2.45), full),
        level(0.78, (0.62, 2.45), full),
        level(0.83, (0.20, 2.45), full),
        level(0.86, (ws(0.86), 2.72), full),
        level(1.22, (ws(1.22), rw(1.22)), (0.13, w - 0.13)),
        level(1.28, (ws(1.28), rw(1.28)), (0.43, w - 0.43)),
    ];
    let (floor, dashboard, screen, door, side, roof, rear, parcel) = (0, 1, 2, 3, 4, 5, 6, 7);
    let shell = body(
        &levels,
        &[
            [floor, rear, door, door],     // toe board
            [floor, rear, door, door],     // footwell under the dash
            [dashboard, rear, door, door], // knee bolster
            [dashboard, rear, door, door], // instrument panel
            [dashboard, rear, door, door], // dashboard top
            [screen, parcel, door, door],  // windscreen's foot, parcel shelf
            [screen, screen, side, side],  // windscreen, rear window, side glass
            [roof, roof, roof, roof],      // header, roof crown
        ],
        (floor, roof),
        vec![
            carpet, dash, glass, doors, side_glass, headliner, bulkhead, shelf,
        ],
    )?;
    // Two front seats and a rear bench, each reclining; the seats row over each seat's area seen
    // from above, the hard row over its other faces. Headrests are the hard row: the seats row
    // already holds the whole seat.
    let front = raked_seat(1.02, (1.40, 1.64), 0.10, (0.10, 0.32, 0.90));
    let bench = raked_seat(1.92, (2.24, 2.34), 0.08, (0.10, 0.36, 0.80));
    let (front_width, bench_y) = (0.46, (0.08, w - 0.08));
    let bench_width = bench_y.1 - bench_y.0;
    let front_seats = seat_blend(
        "front seats",
        m::SEATS,
        0.2,
        &front,
        front_width,
        x_extent(&front) * front_width,
    )?;
    let rear_bench = seat_blend(
        "rear bench",
        m::SEATS,
        0.2,
        &bench,
        bench_width,
        x_extent(&bench) * bench_width,
    )?;
    let trim = surface("headrests and wheel", &[part(m::HARD, 1.0, 0.03)])?;
    let console = surface(
        "centre console",
        &[part(m::HARD, 0.5, 0.05), part(m::CARPET, 0.5, 0.0)],
    )?;
    let mut solids = Vec::new();
    // The driver on the left (y low), the passenger on the right; the console between them.
    for y0 in [0.15, w - 0.15 - front_width] {
        let y = (y0, y0 + front_width);
        solids.push(Prism {
            section: front.clone(),
            y,
            material: front_seats.clone(),
        });
        solids.push(block(
            (1.66, 1.80),
            (y.0 + 0.11, y.1 - 0.11),
            (0.95, 1.13),
            &trim,
        ));
    }
    solids.push(Prism {
        section: bench,
        y: bench_y,
        material: rear_bench,
    });
    // Headrests on the two outer rear places; the middle place has none.
    for y in [(0.18, 0.42), (w - 0.42, w - 0.18)] {
        solids.push(block((2.30, 2.42), y, (0.85, 1.00), &trim));
    }
    solids.push(block(
        (0.64, 1.50),
        (0.5 * w - 0.08, 0.5 * w + 0.08),
        (0.04, 0.48),
        &console,
    ));
    // The steering wheel, 0.36 m across, square to a column rising 25° toward the driver.
    let tilt = 25.0_f64.to_radians();
    solids.push(plate(
        (0.86, 0.70),
        (-tilt.sin(), tilt.cos()),
        (0.18, 0.03),
        (0.20, 0.56),
        &trim,
    ));
    Ok(Space {
        room: shell.with_solids(&solids)?,
        air: Air::standard(),
        sources: sources(
            v(0.70, 0.5 * w, 0.93),
            v(0.78, 0.13, 0.42),
            v(0.78, w - 0.13, 0.42),
        ),
        // The far listener sits a little off the cabin's centre line, as a passenger does.
        positions: positions(v(1.30, 0.38, 0.95), v(2.02, 0.5 * w + 0.08, 0.93)),
        non_diffuse: false,
        seam_hz: None,
        max_time_s: 1.0,
        occupancy: "windows closed, no passengers",
        reference: Reference {
            slack_s: 0.02,
            ..gated(
                Decay::T20,
                octaves([
                    (0.37, 0.59),
                    (0.15, 0.24),
                    (0.08, 0.15),
                    (0.06, 0.08),
                    (0.05, 0.09),
                    (0.05, 0.07),
                ]),
                "Soeta Figs. 4–6: two cars, all seats, read off figures (±0.02 s)",
            )
        },
        notes: vec![
            "a mid-size saloon's cabin in section, 1.48 m wide: the toe board and dashboard ahead, the windscreen raked at 27°, side glass leaning in above the belt line, a crowned roof, the rear window raked down to the parcel shelf",
            "two reclining front seats and a rear bench as solids, the seats row over each one's area seen from above and the hard row over the rest; four headrests and the steering wheel as hard solids, the centre console half carpeted",
            "glazing is the glazed-tile row (small stiff panes, not a room's window panel) with 5 cm of curvature as depth; the pillars' fabric and the door cards' padded inserts are the carpet-on-foam row, the headliner (fabric on a fibre board) the glass wool row, the floor carpet on underlay; no car-trim rows exist, so these are stand-ins",
            "the sources stand for the dashboard centre and the front doors' loudspeakers; the near listener is the driver, the far one sits in the middle of the rear bench, both leaning a little forward",
        ],
    })
}

pub fn cargo_van() -> Result<Space, Error> {
    let size = v(3.2, 1.75, 1.4);
    let floor = surface("plywood load floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let bulkhead = surface(
        "bulkhead",
        &[part(m::WOOD_LINING, 0.6, 0.0), part(m::HARD, 0.4, 0.05)],
    )?;
    let doors = surface(
        "rear doors",
        &[part(m::WOOD_LINING, 0.5, 0.0), part(m::HARD, 0.5, 0.05)],
    )?;
    let lined = surface(
        "lined sides",
        &[part(m::WOOD_LINING, 0.85, 0.0), part(m::HARD, 0.15, 0.1)],
    )?;
    let steel = surface("bare steel", &[part(m::HARD, 1.0, 0.05)])?;
    // A lined van's roof carries a needle-felt lining glued to the steel: the thin carpet row.
    let felt = surface("felt roof lining", &[part(m::CARPET_THIN, 1.0, 0.0)])?;
    // The load space of a long-wheelbase panel van: vertical sides lined with plywood to 1 m, the
    // bare steel above leaning in 9 cm to a roof crowned 10 cm, between the cab's bulkhead and the
    // rear doors.
    let (wood, front, rear, side, top, roof) = (0, 1, 2, 3, 4, 5);
    let shell = body(
        &[
            level(0.0, (0.0, size.x), (0.0, size.y)),
            level(1.0, (0.0, size.x), (0.0, size.y)),
            level(1.30, (0.0, size.x), (0.09, 1.66)),
            level(size.z, (0.0, size.x), (0.40, 1.35)),
        ],
        &[
            [front, rear, side, side],
            [front, rear, top, top],
            [front, rear, top, top],
        ],
        (wood, roof),
        vec![floor, bulkhead, doors, lined, steel, felt],
    )?;
    // The rear wheel arches, boxed in steel, either side over the rear axle.
    let arch = surface("wheel arches", &[part(m::HARD, 1.0, 0.0)])?;
    let solids = [
        block((1.95, 2.80), (0.03, 0.24), (0.03, 0.33), &arch),
        block((1.95, 2.80), (1.51, 1.72), (0.03, 0.33), &arch),
    ];
    Ok(space(
        shell.with_solids(&solids)?,
        layout(size),
        1.2,
        "empty load space, doors closed",
        reported(
            Decay::T20,
            mid((0.3, 0.7)),
            "estimate: no published measurement",
        ),
        vec![
            "a panel van's load space in section: vertical sides to the waist, the upper sides leaning in to a crowned roof; the rear wheel arches as solids",
            "no row for sheet steel: the hard row stands for the bare panels, ribbed 5 cm; plywood lining (the wood lining row) on the sides to 1 m, most of the bulkhead and half the rear doors; a plywood load floor; a needle-felt lining on the roof (the thin carpet row)",
            "empty: the two crates of the earlier model are gone",
        ],
    ))
}

pub fn city_bus() -> Result<Space, Error> {
    let floor = surface(
        "vinyl floor, steps and podium",
        &[part(m::WOOD_FLOOR, 0.5, 0.0), part(m::HARD, 0.5, 0.0)],
    )?;
    let front = surface(
        "front panel and destination box",
        &[part(m::HARD, 1.0, 0.1)],
    )?;
    let left = surface("side panels", &[part(m::HARD, 1.0, 0.1)])?;
    // The front and middle doors are glazed from top to bottom.
    let right = surface(
        "side panels and doors",
        &[part(m::HARD, 0.78, 0.1), part(m::GLASS, 0.22, 0.0)],
    )?;
    let rear = surface("rear wall", &[part(m::HARD, 1.0, 0.05)])?;
    let screen = surface("windscreen", &[part(m::GLASS, 1.0, 0.0)])?;
    let rear_window = surface(
        "rear window",
        &[part(m::GLASS, 0.5, 0.0), part(m::HARD, 0.5, 0.05)],
    )?;
    // Grab rails and poles are left out as solids and stand in the depth.
    let windows = surface(
        "side windows",
        &[part(m::GLASS, 0.85, 0.0), part(m::HARD, 0.15, 0.1)],
    )?;
    let cove = surface(
        "air ducts and lights",
        &[part(m::HARD, 0.7, 0.1), part(m::PERFORATED_METAL, 0.3, 0.0)],
    )?;
    let ceiling = surface("ceiling", &[part(m::HARD, 1.0, 0.1)])?;
    // A 12 m low-floor bus inside, 2.40 m wide: two steps up to a podium over the rear axle and
    // engine, windows from 1.0 to 2.0 m leaning in 5 cm, air ducts in a cove either side of a flat
    // ceiling at 2.30 m, the windscreen raked 12 cm and the destination box above it.
    let (w, l) = (2.40, 11.0);
    let (fl, fr, lt, rt, rr, sc, rw, win, cv, ce) = (0, 1, 2, 3, 4, 5, 6, 7, 8, 9);
    let shell = body(
        &[
            level(0.0, (0.0, 7.60), (0.0, w)),
            level(0.17, (0.0, 7.60), (0.0, w)),
            level(0.18, (0.0, 7.95), (0.0, w)),
            level(0.34, (0.0, 7.95), (0.0, w)),
            level(0.35, (0.0, l), (0.0, w)),
            level(1.0, (0.0, l), (0.0, w)),
            level(2.0, (0.12, l), (0.05, w - 0.05)),
            level(2.30, (0.40, l), (0.40, w - 0.40)),
        ],
        &[
            [fr, fl, lt, rt], // the first step's riser
            [fr, fl, lt, rt], // its tread
            [fr, fl, lt, rt], // the second riser
            [fr, fl, lt, rt], // the podium
            [fr, rr, lt, rt],
            [sc, rw, win, win],
            [fr, rr, cv, cv],
        ],
        (fl, ce),
        vec![
            floor,
            front,
            left,
            right,
            rear,
            screen,
            rear_window,
            windows,
            cove,
            ceiling,
        ],
    )?;
    let hard = surface(
        "dashboard, wheel and wheel housings",
        &[part(m::HARD, 1.0, 0.05)],
    )?;
    let partition = surface(
        "driver's cab partition",
        &[part(m::HARD, 0.5, 0.0), part(m::PLATE_GLASS, 0.5, 0.0)],
    )?;
    // Seats in rows at a 0.78 m pitch: the medium upholstered row over the seating block's area
    // (each seat's pitch by its width), the hard row over the rest. Low-floor seats hang off the
    // side wall, their cushions at 0.43 m; on the podium they stand 0.35 m higher.
    let (pitch, double) = (0.78, 0.89);
    let low = |f: f64| raked_seat(f, (f + 0.43, f + 0.48), 0.07, (0.33, 0.43, 1.08));
    let high = |f: f64| raked_seat(f, (f + 0.43, f + 0.48), 0.07, (0.68, 0.78, 1.43));
    let rows = seat_blend(
        "seat rows",
        m::MEDIUM_SEATS,
        0.3,
        &low(0.0),
        double,
        pitch * double,
    )?;
    // The seat over the front wheel housing, the rear bench and the driver's seat stand alone:
    // the row lies over their own area seen from above.
    let perched = raked_seat(2.20, (2.62, 2.70), 0.08, (0.45, 0.85, 1.45));
    let bench = raked_seat(10.35, (10.78, 10.86), 0.08, (0.68, 0.78, 1.55));
    let driver = raked_seat(1.02, (1.40, 1.50), 0.08, (0.40, 0.55, 1.35));
    let alone = |label: &str, section: &[(f64, f64)], width: f64| {
        seat_blend(
            label,
            m::MEDIUM_SEATS,
            0.3,
            section,
            width,
            x_extent(section) * width,
        )
    };
    let bench_y = (0.06, w - 0.06);
    let mut solids = vec![
        // The driver's cab at the front left: the dashboard, the wheel, the seat and the partition
        // behind it, glazed above.
        block((0.05, 0.45), (0.10, 1.00), (0.50, 0.95), &hard),
        plate(
            (0.75, 0.90),
            (-(30.0_f64.to_radians().cos()), 30.0_f64.to_radians().sin()),
            (0.25, 0.03),
            (0.30, 0.80),
            &hard,
        ),
        Prism {
            material: alone("driver's seat", &driver, 0.54)?,
            section: driver,
            y: (0.28, 0.82),
        },
        block((1.62, 1.66), (0.08, 1.05), (0.05, 1.85), &partition),
        // The front wheel housings, a double seat perched on the left one.
        block((2.00, 3.10), (0.04, 0.58), (0.03, 0.40), &hard),
        block((2.00, 3.10), (1.82, 2.36), (0.03, 0.40), &hard),
        Prism {
            material: alone("seat over the wheel", &perched, double)?,
            section: perched,
            y: (0.06, 0.06 + double),
        },
        Prism {
            material: alone("rear bench", &bench, bench_y.1 - bench_y.0)?,
            section: bench,
            y: bench_y,
        },
    ];
    // Double seats either side of a 0.5 m aisle: two rows ahead of the middle door, which opens on
    // the right opposite the wheelchair bay, one behind it, and three on the podium.
    for y in [(0.06, 0.06 + double), (w - 0.06 - double, w - 0.06)] {
        for f in [3.30, 4.08, 6.55] {
            solids.push(Prism {
                section: low(f),
                y,
                material: rows.clone(),
            });
        }
        for f in [8.05, 8.83, 9.61] {
            solids.push(Prism {
                section: high(f),
                y,
                material: rows.clone(),
            });
        }
    }
    Ok(space(
        shell.with_solids(&solids)?,
        (
            sources(
                v(1.85, 1.20, 1.50),
                v(1.85, 0.51, 1.50),
                v(1.85, 1.89, 1.50),
            ),
            positions(v(5.60, 1.25, 1.60), v(10.55, 1.20, 1.53)),
        ),
        1.5,
        "no passengers",
        reported(
            Decay::T20,
            mid((0.4, 0.8)),
            "estimate: no published measurement",
        ),
        vec![
            "a low-floor bus in section: two steps up to a podium over the rear axle, windows leaning in above the waist, air ducts and lights in a cove either side of a flat ceiling, the windscreen raked under a destination box",
            "the driver's cab as solids (dashboard, wheel, seat, a partition glazed above), the front wheel housings with a seat perched on one, 12 double seats in rows and a rear bench of five; the medium upholstered row over the rows' seating area (and the lone seats' own), the hard row over the rest",
            "windows and the glazed doors are the window glass row; the ducts' grilles perforated metal; poles and grab rails left as depth",
            "the sources stand at the front of the saloon behind the cab; the near listener stands in the aisle by the middle door, the far one sits in the middle of the rear bench",
        ],
    ))
}

pub fn train_carriage() -> Result<Space, Error> {
    let floor = surface("floor", &[part(m::CARPET, 1.0, 0.01)])?;
    let ends = surface(
        "end partitions",
        &[part(m::PLASTERBOARD, 0.6, 0.05), part(m::GLASS, 0.4, 0.0)],
    )?;
    let lower = surface("side panels", &[part(m::PLASTERBOARD, 1.0, 0.1)])?;
    let windows = surface(
        "window band",
        &[part(m::GLASS, 0.65, 0.0), part(m::PLASTERBOARD, 0.35, 0.1)],
    )?;
    let upper = surface(
        "wall above the windows",
        &[part(m::PLASTERBOARD, 1.0, 0.05)],
    )?;
    let ceiling = surface(
        "ceiling",
        &[
            part(m::PERFORATED_WOOD, 0.3, 0.05),
            part(m::PLASTERBOARD, 0.7, 0.0),
        ],
    )?;
    // An intercity saloon 20 m long and 2.80 m wide at the floor: trim panels to the window sill
    // at 0.75 m, the body leaning in 7 cm to the window heads at 1.65 m and 12 cm to the luggage
    // racks, then a coved ceiling rising to 2.35 m, between end partitions with glazed doors.
    let (l, w) = (20.0, 2.80);
    let (fl, end, low, win, up, ce) = (0, 1, 2, 3, 4, 5);
    let shell = body(
        &[
            level(0.0, (0.0, l), (0.0, w)),
            level(0.75, (0.0, l), (0.0, w)),
            level(1.65, (0.0, l), (0.07, w - 0.07)),
            level(1.90, (0.0, l), (0.12, w - 0.12)),
            level(2.18, (0.0, l), (0.45, w - 0.45)),
            level(2.35, (0.0, l), (0.95, w - 0.95)),
        ],
        &[
            [end, end, low, low],
            [end, end, win, win],
            [end, end, up, up],
            [end, end, ce, ce],
            [end, end, ce, ce],
        ],
        (fl, ce),
        vec![floor, ends, lower, windows, upper, ceiling],
    )?;
    // Reclining double seats in rows 0.95 m apart, 2 + 2 about a 0.56 m aisle, all facing the end
    // the sources stand at: the upholstered row over the seating block's area (each seat's pitch
    // by its width), the hard row over the rest.
    let (pitch, double, rows) = (0.95, 1.0, 18);
    let seat = |f: f64| raked_seat(f, (f + 0.48, f + 0.56), 0.10, (0.25, 0.45, 1.18));
    let upholstery = seat_blend("seats", m::SEATS, 0.3, &seat(0.0), double, pitch * double)?;
    let rack = surface("luggage racks", &[part(m::HARD, 1.0, 0.05)])?;
    let mut solids = vec![
        block((0.40, l - 0.40), (0.14, 0.52), (1.78, 1.83), &rack),
        block((0.40, l - 0.40), (w - 0.52, w - 0.14), (1.78, 1.83), &rack),
    ];
    for i in 0..rows {
        let f = 1.6 + pitch * i as f64;
        for y in [(0.12, 0.12 + double), (w - 0.12 - double, w - 0.12)] {
            solids.push(Prism {
                section: seat(f),
                y,
                material: upholstery.clone(),
            });
        }
    }
    Ok(space(
        shell.with_solids(&solids)?,
        (
            sources(v(1.0, 1.40, 1.60), v(1.0, 0.62, 1.60), v(1.0, 2.18, 1.60)),
            positions(v(8.48, 0.86, 1.22), v(16.08, 1.94, 1.22)),
        ),
        1.5,
        "no passengers",
        reported(
            Decay::T20,
            mid((0.3, 0.6)),
            "estimate: no published measurement",
        ),
        vec![
            "an intercity saloon in section: the body leaning in above the window sill, a coved ceiling, end partitions with glazed doors (the window glass row over 40 %)",
            "36 reclining double seats in 18 rows as solids, the upholstered row over the seating block's area (pitch by width) and the hard row over the rest; luggage racks the length of both sides above the windows",
            "trim panels are the plasterboard row, the ceiling's air grilles perforated wood; the floor is carpet",
            "the sources stand in the aisle at one end; the listeners sit in aisle seats facing them, leaning a little forward, in the eighth and sixteenth rows",
        ],
    ))
}

pub fn lift_car() -> Result<Space, Error> {
    let walls = surface(
        "walls",
        &[part(m::HARD, 0.75, 0.0), part(m::PLATE_GLASS, 0.25, 0.0)],
    )?;
    let floor = surface("floor", &[part(m::TILE, 1.0, 0.0)])?;
    let ceiling = surface(
        "ceiling",
        &[
            part(m::HARD, 0.7, 0.05),
            part(m::PERFORATED_METAL, 0.3, 0.05),
        ],
    )?;
    let steel = || surface("doors, jambs and sill", &[part(m::HARD, 1.0, 0.0)]);
    // A 1.6 by 1.4 m car, 2.3 m high, its centre-opening doors 0.9 m wide and 2.1 m high set 6 cm
    // back in the front wall at x = 0.
    let room = Room::stepped_regions(&[
        Region {
            plan: vec![
                (0.0, 0.0),
                (1.6, 0.0),
                (1.6, 1.4),
                (0.0, 1.4),
                (0.0, 1.15),
                (0.0, 0.25),
            ],
            materials: [floor, ceiling, walls],
            height: 2.3,
        },
        Region {
            plan: vec![(-0.06, 0.25), (0.0, 0.25), (0.0, 1.15), (-0.06, 1.15)],
            materials: [steel()?, steel()?, steel()?],
            height: 2.1,
        },
    ])?;
    // A handrail 4 cm off the rear and side walls at 0.9 m, and the car operating panel on the
    // right-hand wall by the door.
    let rail = surface("handrails", &[part(m::HARD, 1.0, 0.0)])?;
    let panel = surface("operating panel", &[part(m::HARD, 1.0, 0.01)])?;
    let solids = [
        block((1.52, 1.56), (0.15, 1.25), (0.88, 0.92), &rail),
        block((0.45, 1.45), (0.04, 0.08), (0.88, 0.92), &rail),
        block((0.55, 1.45), (1.32, 1.36), (0.88, 0.92), &rail),
        block((0.10, 0.40), (1.355, 1.38), (0.85, 1.95), &panel),
    ];
    Ok(space(
        room.with_solids(&solids)?,
        (
            sources(
                v(0.35, 0.70, 1.50),
                v(0.35, 0.308, 1.50),
                v(0.35, 1.092, 1.50),
            ),
            positions(v(0.72, 0.588, 1.60), v(1.248, 0.812, 1.60)),
        ),
        2.5,
        "empty, doors closed",
        reported(
            Decay::T30,
            mid((0.4, 1.2)),
            "estimate: no published measurement",
        ),
        vec![
            "no row for steel: the hard row stands for the panels; a mirror is the plate glass row, the vent perforated metal",
            "the doors set back in a shallow recess in the front wall; handrails on three walls and the operating panel as thin solids",
            "the talker and the listeners stand, at 1.5 and 1.6 m",
        ],
    ))
}
