use super::*;

pub fn recital_hall() -> Result<Space, Error> {
    // The long axis is x, the stage across the x = 0 end and the listeners facing it (−x). The
    // seats are solids now, and they take less of the sound as solids than as a floor blend
    // (their sides and the aisles between them are hard), so the walls carry what the measured
    // halls' audience simulation did: thin timber panelling over a cavity on the lower walls (the
    // panel absorber row) and velour drapes behind the galleries.
    let size = v(32.0, 20.0, 12.0);
    let walls = surface(
        "hall walls",
        &[
            part(m::PLASTER, 0.32, 1.5),
            part(m::PLASTERBOARD, 0.10, 1.5),
            part(m::WOOD_LINING, 0.05, 1.0),
            part(m::BASS_TRAP, 0.30, 0.0),
            part(m::VELOUR, 0.13, 0.2),
            part(m::GLASS, 0.1, 0.5),
        ],
    )?;
    // The seats that were most of this floor are the seating blocks below; the aisles around them
    // are carpeted, the front by the stage parquet.
    let floor = surface(
        "stalls floor",
        &[part(m::PARQUET, 0.1, 0.0), part(m::CARPET, 0.9, 0.01)],
    )?;
    let ceiling = surface(
        "hall ceiling",
        &[part(m::PLASTER, 0.7, 1.5), part(m::PLASTERBOARD, 0.3, 1.5)],
    )?;
    let stage_wall = surface(
        "stage wall",
        &[
            relief(m::WOOD_LINING, 0.35, 0.3),
            relief(m::PLASTER, 0.35, 0.3),
            part(m::BASS_TRAP, 0.3, 0.0),
        ],
    )?;
    // Velour drapes over a third of the rear wall, behind the last rows and the rear gallery, keep
    // its echo off the stage; the doors are timber.
    let rear = surface(
        "rear wall",
        &[
            part(m::PLASTERBOARD, 0.35, 1.5),
            part(m::WOOD_LINING, 0.20, 1.0),
            part(m::BASS_TRAP, 0.10, 0.0),
            part(m::VELOUR, 0.35, 0.2),
        ],
    )?;
    let faces = [stage_wall, rear, walls.clone(), walls, floor, ceiling];
    let hard = surface("hard", &[part(m::HARD, 1.0, 0.0)])?;
    let stage = surface("stage", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let riser = surface("stage risers", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let front = surface(
        "gallery fronts",
        &[
            relief(m::WOOD_LINING, 0.6, 0.15),
            relief(m::PLASTER, 0.4, 0.15),
        ],
    )?;
    let column = surface("columns", &[part(m::PLASTER, 1.0, 0.0)])?;
    let pilaster = surface("pilasters", &[part(m::PLASTER, 1.0, 0.0)])?;
    let rib = surface("ceiling ribs", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    // The stalls: 24 rows of 26 seats (two banks, either side of a cross aisle), each bank three
    // blocks between two aisles, standing on the floor to the seat backs' height; the rear rows run
    // under the rear gallery. One block per bank keeps the seats' faces open to the room: a row
    // solid hides most of its faces from the sound.
    let blocks = [(1.6, 5.0), (6.2, 13.8), (15.0, 18.4)];
    let banks = [(7.6, 17.6), (18.8, 30.8)];
    let mut stalls: Vec<Prism> = banks
        .iter()
        .flat_map(|&x| blocks.map(|y| block(x, y, (0.0, 0.9), &hard)))
        .collect();
    let area: f64 = 14.4 * banks.iter().map(|b| b.1 - b.0).sum::<f64>();
    seating("stalls seats", (m::SEATS, 0.5), area, &mut stalls)?;
    // Side galleries along both long walls at 4.5 m, three rows deep (each one solid: the slab and
    // its seats), and a rear gallery of three stepped rows across the far end, each with its
    // front.
    let (gallery, level) = ((8.0, 29.3), 4.5);
    let mut banks = Vec::new();
    let mut solids = vec![
        block((0.1, 6.5), (0.1, 19.9), (0.0, 0.8), &stage),
        // Two timber risers at the back of the stage.
        block((0.4, 1.4), (5.0, 15.0), (0.84, 1.24), &riser),
        block((1.5, 2.5), (4.0, 16.0), (0.84, 1.04), &riser),
    ];
    for (slab, lip) in [((0.08, 3.0), (3.05, 3.17)), ((17.0, 19.92), (16.83, 16.95))] {
        banks.push(block(gallery, slab, (level, level + 0.9), &hard));
        solids.push(block(gallery, lip, (level - 0.1, level + 1.2), &front));
        // Slender columns under the gallery, in the side aisle.
        let y = if lip.0 < 10.0 {
            (1.1, 1.4)
        } else {
            (18.6, 18.9)
        };
        solids.extend(row_of_blocks(
            7,
            Axis::X,
            (9.0, 28.5),
            0.3,
            y,
            (0.05, level - 0.15),
            &column,
        ));
    }
    banks.push(stepped_bank(
        (29.6, 31.9),
        3,
        (level, level + 0.35, 0.35),
        (0.1, 19.9),
        &hard,
    ));
    solids.push(block(
        (29.4, 29.52),
        (0.1, 19.9),
        (level - 0.1, level + 1.2),
        &front,
    ));
    let top = 2.0 * (gallery.1 - gallery.0) * 2.85 + 2.3 * 19.8;
    seating("gallery seats", (m::SEATS, 0.5), top, &mut banks)?;
    solids.extend(stalls);
    solids.extend(banks);
    // Ten pilasters a side above the galleries and ten ceiling ribs over the stalls.
    solids.extend(pilasters_and_ribs(
        size,
        Axis::X,
        gallery,
        10,
        (0.6, 0.5, (5.9, 10.6)),
        (10, (11.3, 11.8), 0.5),
        &pilaster,
        &rib,
    ));
    // The sources on the stage in front of the risers; the listeners in the two aisles of the
    // stalls, at seated ear height, so that seats stand within reach of neither.
    let centre = v(3.2, 10.0, 0.8 + 1.5);
    let spread = v(0.0, 2.5, 0.0);
    Ok(space(
        Room::box_with_prisms(v(0.0, 0.0, 0.0), size, faces, &solids)?,
        (
            sources(centre, centre - spread, centre + spread),
            positions(v(12.0, 14.45, 1.2), v(28.0, 5.55, 1.2)),
        ),
        4.0,
        "unoccupied upholstered seats, empty stage",
        gated(
            Decay::T30,
            recital_range(),
            "DAGA Table 2: two halls of 7,700–8,000 m³ with audience simulation",
        ),
        vec![
            "the long axis is x now, the stage at x = 0; a stage 0.8 m high across the near end with two timber risers on it",
            "the stalls as six blocks of seats standing to the seat backs' height (0.9 m), between two aisles and either side of a cross aisle; the seats row over their floor area (about four fifths of their faces, the top) and the hard row over the rest; carpeted aisles",
            "side galleries at 4.5 m on slender columns, three rows deep, and a rear gallery of three stepped rows, each with its front; the seats row over their seating's area, about three tenths of their faces",
            "plaster walls with thin timber panelling over a cavity on the lower walls (the panel absorber row), velour behind the galleries and over a third of the rear wall, windows; a plaster ceiling",
            "pilasters above the galleries and ceiling ribs as solids; coffers, doors and window recesses still by depth (0.5–1.5 m)",
            "the listeners sit at the aisles, so that no seat stands within their reach",
        ],
    ))
}

pub fn shoebox_hall() -> Result<Space, Error> {
    // The long axis is x, the stage across the x = 0 end and the listeners facing it (−x).
    let size = v(46.0, 24.0, 16.0);
    let walls = surface(
        "hall walls",
        &[
            part(m::PLASTER, 0.55, 1.2),
            part(m::WOOD_LINING, 0.35, 0.6),
            part(m::GLASS, 0.1, 0.3),
        ],
    )?;
    // The seats that were most of this floor are the stalls' blocks; the aisles are wood.
    let floor = surface("stalls floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let ceiling = surface("hall ceiling", &[part(m::PLASTER, 1.0, 1.2)])?;
    let stage_wall = surface(
        "organ wall",
        &[part(m::PLASTER, 0.6, 0.6), part(m::WOOD_LINING, 0.4, 0.6)],
    )?;
    let faces = [
        stage_wall,
        walls.clone(),
        walls.clone(),
        walls.clone(),
        floor,
        ceiling,
    ];
    let hall = Concert {
        size,
        stage: (10.0, 1.0),
        choir: Some((3.1, 4)),
        organ: Some((
            (6.0, 18.0),
            (6.5, 14.0),
            surface(
                "organ case",
                &[part(m::WOOD_LINING, 0.5, 0.0), part(m::HARD, 0.5, 0.5)],
            )?,
        )),
        banks: vec![(11.2, 26.0), (27.2, 44.8)],
        blocks: vec![(1.9, 7.0), (8.2, 15.8), (17.0, 22.1)],
        side: (12.0, 40.2),
        levels: vec![(6.0, 3.2)],
        columns: (8, 1.35),
        rear: vec![(6.0, 40.6)],
        pilasters: (12, 0.7, 0.6, (7.6, 14.2)),
        ribs: (10, (15.2, 15.7)),
    };
    let solids = concert_solids(
        &hall,
        [
            surface("stage", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
            surface(
                "balcony fronts",
                &[
                    relief(m::PLASTER, 0.7, 0.2),
                    relief(m::WOOD_LINING, 0.3, 0.2),
                ],
            )?,
            surface("columns and pilasters", &[part(m::PLASTER, 1.0, 0.0)])?,
            surface("ceiling ribs", &[part(m::PLASTER, 1.0, 0.0)])?,
        ],
    )?;
    let centre = v(5.0, 12.0, 1.0 + 1.5);
    let spread = v(0.0, 3.0, 0.0);
    Ok(space(
        Room::box_with_prisms(v(0.0, 0.0, 0.0), size, faces, &solids)?,
        (
            sources(centre, centre - spread, centre + spread),
            positions(v(16.0, 16.4, 1.2), v(39.0, 7.6, 1.2)),
        ),
        7.0,
        "unoccupied upholstered seats, empty stage",
        gated(
            Decay::T30,
            shoebox_range(),
            "DAGA Table 2: seven shoebox halls with audience simulation",
        ),
        vec![
            "the long axis is x now, the stage at x = 0: a stage 1 m high across the near end, a choir's four stepped rows at its back and an organ case on the wall above them",
            "the stalls as six blocks of seats standing to the seat backs' height (0.9 m), between two aisles and either side of a cross aisle, on a wood floor; the seats row over their floor area (about four fifths of their faces, the top) and the hard row over the rest",
            "side balconies at 6 m on columns, three rows deep, and a rear balcony of five stepped rows, each with its front; the seats row over their seating's area, the hard row over the rest",
            "pilasters above the balconies and ceiling ribs as solids; statues and coffers still by depth (0.6–1.2 m)",
            "the listeners sit at the aisles, so that no seat stands within their reach",
        ],
    ))
}

pub fn scoring_stage() -> Result<Space, Error> {
    let size = v(33.0, 22.0, 10.0);
    // The steel frame's columns and the roof trusses are solids now; what stays as depth is the
    // diffusers between them.
    let walls = surface(
        "walls",
        &[
            relief(m::WOOD_LINING, 0.3, 0.5),
            relief(m::PLASTER, 0.4, 0.5),
            part(m::VELOUR, 0.3, 0.2),
        ],
    )?;
    // The control room's window is a fifth of the far end wall, 2.5 m up.
    let window_wall = surface(
        "control room wall",
        &[
            relief(m::WOOD_LINING, 0.25, 0.5),
            relief(m::PLASTER, 0.25, 0.5),
            part(m::VELOUR, 0.3, 0.2),
            part(m::PLATE_GLASS, 0.2, 0.0),
        ],
    )?;
    let floor = surface("floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let ceiling = surface(
        "ceiling",
        &[
            relief(m::PLASTER, 0.5, 0.5),
            part(m::GLASS_WOOL, 0.2, 0.0),
            relief(m::WOOD_LINING, 0.3, 0.5),
        ],
    )?;
    let column = surface("columns", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let truss = surface("roof trusses", &[part(m::HARD, 1.0, 0.3)])?;
    let riser = surface("risers", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let reflector = surface("reflectors", &[part(m::WOOD_LINING, 1.0, 0.1)])?;
    // Two tiers of risers across the stage's back for the brass and percussion, and three
    // reflectors hung over the orchestra.
    let mut solids = vec![Prism {
        section: vec![
            (1.0, 0.0),
            (5.0, 0.0),
            (5.0, 0.3),
            (3.0, 0.3),
            (3.0, 0.6),
            (1.0, 0.6),
        ],
        y: (4.0, 18.0),
        material: riser,
    }];
    for x in [(5.5, 8.5), (9.0, 12.0), (12.5, 15.5)] {
        solids.push(block(x, (6.0, 16.0), (7.0, 7.1), &reflector));
    }
    solids.extend(pilasters_and_ribs(
        size,
        Axis::X,
        (1.0, 32.0),
        8,
        (0.5, 0.4, (0.05, 9.0)),
        (7, (9.0, 9.7), 0.4),
        &column,
        &truss,
    ));
    let faces = [
        walls.clone(),
        window_wall,
        walls.clone(),
        walls,
        floor,
        ceiling,
    ];
    Ok(space(
        Room::box_with_prisms(v(0.0, 0.0, 0.0), size, faces, &solids)?,
        (
            sources(v(10.0, 11.0, 1.4), v(10.0, 7.0, 1.4), v(10.0, 15.0, 1.4)),
            positions(v(15.0, 10.6, 3.0), v(27.0, 12.2, 4.0)),
        ),
        5.0,
        "empty stage, curtains over 30 % of the walls",
        reported(
            Decay::T30,
            mid((1.0, 2.2)),
            "Murphy 2013: three stages, mid-band values in prose",
        ),
        vec![
            "the near position is a tree above the conductor, the far a pair of room microphones",
            "two tiers of risers across the stage's back, three reflectors hung over the orchestra at 7 m, the steel frame's columns (timber-clad) along both long walls and seven roof trusses as solids",
            "the control room's window as a fifth of the far end wall; diffusers and curtain folds by depth (0.2–0.5 m)",
        ],
    ))
}

pub fn horseshoe_opera() -> Result<Space, Error> {
    // The flown scenery, the masking and the stage itself are solids now; the fly tower keeps its
    // brick, the fly galleries' timber and the drapes stored against its walls.
    let stage = [
        surface("stage floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
        surface(
            "grid",
            &[part(m::BRICK, 0.6, 1.0), part(m::WOOD_LINING, 0.4, 1.0)],
        )?,
        surface(
            "stage walls",
            &[
                part(m::BRICK, 0.6, 0.0),
                part(m::WOOD_LINING, 0.25, 0.5),
                part(m::VELOUR, 0.15, 0.5),
            ],
        )?,
    ];
    let arch = [
        surface("pit", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
        surface("proscenium soffit", &[part(m::PLASTER, 1.0, 0.0)])?,
        surface("proscenium", &[part(m::PLASTER, 1.0, 0.0)])?,
    ];
    // The seats that were most of the stalls' floor are blocks below; the aisles are wood. The
    // boxes open behind the horseshoe wall's plane, their parapets proud of it by less than
    // 0.3 m: the wall is their openings (velour-lined boxes, the velour row), the boxes' thin
    // timber fronts and partitions over their hollows (the panel absorber row) and their parapets.
    let hall = [
        surface("stalls floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
        surface(
            "auditorium ceiling",
            &[
                relief(m::WOOD_LINING, 0.5, 0.2),
                relief(m::PLASTER, 0.5, 0.2),
            ],
        )?,
        surface(
            "tiers of boxes",
            &[
                part(m::VELOUR, 0.58, 1.0),
                part(m::BASS_TRAP, 0.15, 0.0),
                relief(m::WOOD_LINING, 0.12, 1.0),
                relief(m::PLASTER, 0.15, 1.0),
            ],
        )?,
    ];
    let [stage_floor, stage_ceiling, stage_walls] = stage;
    let [arch_floor, arch_ceiling, arch_walls] = arch;
    let [hall_floor, hall_ceiling, hall_walls] = hall;
    let room = Room::stepped_regions(&[
        Region {
            plan: vec![
                (0.0, 0.0),
                (14.0, 0.0),
                (14.0, 7.0),
                (14.0, 17.0),
                (14.0, 24.0),
                (0.0, 24.0),
            ],
            materials: [stage_floor, stage_ceiling, stage_walls],
            height: 26.0,
        },
        Region {
            plan: vec![(14.0, 7.0), (15.0, 7.0), (15.0, 17.0), (14.0, 17.0)],
            materials: [arch_floor, arch_ceiling, arch_walls],
            height: 10.0,
        },
        Region {
            plan: vec![
                (15.0, 1.0),
                (28.0, 1.0),
                (34.0, 3.5),
                (37.5, 8.0),
                (38.0, 12.0),
                (37.5, 16.0),
                (34.0, 20.5),
                (28.0, 23.0),
                (15.0, 23.0),
                (15.0, 17.0),
                (15.0, 7.0),
            ],
            materials: [hall_floor, hall_ceiling, hall_walls],
            height: 17.0,
        },
    ])?;
    let boards = surface("stage", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let rail = surface("pit rail", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let scenery = surface(
        "flown scenery",
        &[part(m::VELOUR, 0.4, 0.0), part(m::HARD, 0.6, 0.0)],
    )?;
    let masking = surface("masking", &[part(m::VELOUR, 1.0, 0.2)])?;
    let hard = surface("hard", &[part(m::HARD, 1.0, 0.0)])?;
    // The stage 1.1 m above the stalls, its apron through the proscenium, and the pit's rail.
    let mut solids = vec![
        block((0.1, 13.85), (0.1, 23.9), (0.05, 1.1), &boards),
        block((13.95, 16.0), (7.1, 16.9), (0.05, 1.1), &boards),
        block((20.2, 20.4), (4.0, 20.0), (0.05, 1.0), &rail),
    ];
    // Masking legs either side of the stage, a border behind the proscenium, and five cloths
    // flown out above the arch's height.
    for x in [2.5, 5.5, 8.5, 12.6] {
        for y in [(1.0, 3.6), (20.4, 23.0)] {
            solids.push(block((x, x + 0.1), y, (1.2, 10.5), &masking));
        }
    }
    solids.push(block((13.0, 13.1), (2.0, 22.0), (10.8, 13.5), &masking));
    for x in [1.5, 4.0, 6.5, 9.0, 11.5] {
        solids.push(block((x, x + 0.1), (2.0, 22.0), (14.0, 24.0), &scenery));
    }
    // The stalls on a nearly flat floor, as is usual in a horseshoe house: blocks of seats to the
    // seat backs' height either side of a centre aisle, before and behind a cross aisle, and a
    // last pair under the horseshoe's curve.
    let banks = [
        ((21.0, 28.2), (2.6, 10.8)),
        ((21.0, 28.2), (12.0, 21.4)),
        ((29.2, 34.0), (4.5, 10.8)),
        ((29.2, 34.0), (12.0, 19.5)),
        ((34.8, 36.2), (8.0, 10.8)),
        ((34.8, 36.2), (12.0, 16.0)),
    ];
    let mut stalls: Vec<Prism> = banks
        .iter()
        .map(|&(x, y)| block(x, y, (0.05, 0.9), &hard))
        .collect();
    let top: f64 = banks.iter().map(|&(x, y)| (x.1 - x.0) * (y.1 - y.0)).sum();
    seating("stalls seats", (m::SEATS, 0.5), top, &mut stalls)?;
    solids.extend(stalls);
    let centre = v(11.0, 12.0, 1.1 + 1.5);
    let spread = v(0.0, 3.0, 0.0);
    Ok(space(
        room.with_solids(&solids)?,
        (
            sources(centre, centre - spread, centre + spread),
            positions(v(22.5, 11.4, 1.2), v(35.0, 11.4, 1.2)),
        ),
        5.0,
        "unoccupied, scenery flown, iron curtain open",
        reported(
            Decay::T20,
            octaves([
                (1.79, 1.79),
                (1.61, 1.61),
                (1.37, 1.37),
                (1.24, 1.24),
                (1.18, 1.18),
                (1.11, 1.11),
            ]),
            "Krauss Table 2: one horseshoe house, iron curtain open",
        ),
        vec![
            "the stage house is a taller coupled volume behind a 10 m proscenium; the stage stands 1.1 m above the stalls, its apron reaching through the arch to the pit's rail",
            "masking legs either side of the stage, a border behind the proscenium and five cloths flown out above the arch's height, as solids",
            "the stalls as six blocks of seats to the seat backs' height on the nearly flat floor, either side of a centre aisle; the seats row over their top area, the hard row over the rest",
            "the tiers of boxes open behind the horseshoe wall, their parapets proud of it by less than 0.3 m: a blend on the wall (box openings as the velour row, the boxes' thin timber fronts as the panel absorber row, parapets as timber and plaster), not geometry",
            "the listeners sit at the centre aisle, so that no seat stands within their reach",
        ],
    ))
}

// The recital hall class: DAGA Table 2's two halls.
fn recital_range() -> Target {
    octaves([
        (1.1, 1.5),
        (1.4, 1.7),
        (1.7, 1.7),
        (1.6, 1.7),
        (1.6, 1.7),
        (1.4, 1.5),
    ])
}

/// The shoebox concert hall class: DAGA Table 2's seven halls.
fn shoebox_range() -> Target {
    octaves([
        (2.0, 3.2),
        (2.0, 3.2),
        (2.1, 2.8),
        (2.0, 2.9),
        (1.9, 2.8),
        (1.7, 2.3),
    ])
}

/// The faces' total area of a solid: its section's perimeter swept along its length, and its two
/// ends. A solid standing on a box's floor has no face there.
fn prism_area(p: &Prism) -> f64 {
    let n = p.section.len();
    let (mut perimeter, mut twice) = (0.0, 0.0);
    for i in 0..n {
        let (a, b) = (p.section[i], p.section[(i + 1) % n]);
        if a.1 != 0.0 || b.1 != 0.0 {
            perimeter += (b.0 - a.0).hypot(b.1 - a.1);
        }
        twice += a.0 * b.1 - b.0 * a.1;
    }
    perimeter * (p.y.1 - p.y.0) + twice.abs()
}

/// Gives `solids` one seating material: `row`, a per-floor-area seating row, over the share of
/// their faces that is the seating's `top` area seen from above (rows and the leg room between
/// them), and the hard row over the rest, so that the seats are counted once. `depth` is the
/// seating's scattering depth: the rows' backs over their cushions where a block stands for
/// several rows, the seats and armrests where each row is a solid.
fn seating(
    label: &str,
    (row, depth): (m::Row, f64),
    top: f64,
    solids: &mut [Prism],
) -> Result<(), Error> {
    let faces: f64 = solids.iter().map(prism_area).sum();
    let share = top / faces;
    let material = surface(
        label,
        &[part(row, share, depth), part(m::HARD, 1.0 - share, depth)],
    )?;
    for solid in solids.iter_mut() {
        solid.material = material.clone();
    }
    Ok(())
}

/// A bank of `steps` treads from `x.0` to `x.1`, rising toward `x.1` (either way along x) over a
/// flat soffit: a gallery's or a choir's seating as one stepped solid. `z` is the soffit, the
/// first tread and the rise per tread.
fn stepped_bank(
    x: (f64, f64),
    steps: usize,
    (soffit, tread, rise): (f64, f64, f64),
    y: (f64, f64),
    material: &Material,
) -> Prism {
    let w = (x.1 - x.0) / steps as f64;
    let mut section = vec![(x.0, soffit), (x.1, soffit)];
    for k in (0..steps).rev() {
        let z = tread + rise * k as f64;
        section.push((x.0 + w * (k + 1) as f64, z));
        section.push((x.0 + w * k as f64, z));
    }
    Prism {
        section,
        y,
        material: material.clone(),
    }
}

/// A range along one axis, low to high, in metres.
type Span = (f64, f64);

/// A concert hall in a box whose long axis is x, its stage across the x = 0 end and its listeners
/// facing it (−x); every length in metres.
struct Concert {
    size: Vec3,
    /// The stage's depth from x = 0 and its height.
    stage: (f64, f64),
    /// A choir's stepped bank at the back of the stage: its depth and rows.
    choir: Option<(f64, usize)>,
    /// An organ case on the stage wall: its extent along y, its height range and its material.
    organ: Option<(Span, Span, Material)>,
    /// The stalls: the banks along x (either side of cross aisles) and the blocks across y
    /// (between aisles), each block standing on the floor to the seat backs' height.
    banks: Vec<(f64, f64)>,
    blocks: Vec<(f64, f64)>,
    /// Side balconies along both long walls over `side` along x: each `(level, depth)`, the
    /// lowest on `columns` columns a side, set `column_y` from its wall.
    side: (f64, f64),
    levels: Vec<(f64, f64)>,
    columns: (usize, f64),
    /// Rear balconies across the far end: each `(level, front)`, stepped up to the rear wall.
    rear: Vec<(f64, f64)>,
    /// Pilasters on the long walls over `side`, and ribs under the ceiling: `(count, width,
    /// depth, heights)` and `(count, heights)`.
    pilasters: (usize, f64, f64, (f64, f64)),
    ribs: (usize, (f64, f64)),
}

/// A [`Concert`]'s solids, made of `[stage, balcony fronts, columns and pilasters, ribs]`; the
/// seats' materials are worked out from their solids.
fn concert_solids(
    hall: &Concert,
    [stage, front, column, rib]: [Material; 4],
) -> Result<Vec<Prism>, Error> {
    let (l, w) = (hall.size.x, hall.size.y);
    let hard = surface("hard", &[part(m::HARD, 1.0, 0.0)])?;
    let mut solids = vec![block(
        (0.1, hall.stage.0),
        (0.1, w - 0.1),
        (0.0, hall.stage.1),
        &stage,
    )];
    // The stalls stand on the floor: no face of theirs is hidden from the room.
    let mut stalls = Vec::new();
    for &x in &hall.banks {
        for &y in &hall.blocks {
            stalls.push(block(x, y, (0.0, 0.9), &hard));
        }
    }
    let length: f64 = hall.banks.iter().map(|b| b.1 - b.0).sum();
    let width: f64 = hall.blocks.iter().map(|b| b.1 - b.0).sum();
    seating("stalls seats", (m::SEATS, 0.5), length * width, &mut stalls)?;
    // Balconies and the choir float: each one solid, its slab and its seats.
    let mut banks = Vec::new();
    let mut top = 0.0;
    if let Some((depth, rows)) = hall.choir {
        let z = hall.stage.1;
        banks.push(stepped_bank(
            (0.3 + depth, 0.3),
            rows,
            (z + 0.05, z + 0.45, 0.45),
            (0.2 * w, 0.8 * w),
            &hard,
        ));
        top += depth * 0.6 * w;
    }
    for (i, &(level, depth)) in hall.levels.iter().enumerate() {
        for (slab, lip, post) in [
            ((0.08, depth), (depth + 0.05, depth + 0.17), hall.columns.1),
            (
                (w - depth, w - 0.08),
                (w - depth - 0.17, w - depth - 0.05),
                w - hall.columns.1,
            ),
        ] {
            banks.push(block(hall.side, slab, (level, level + 0.9), &hard));
            solids.push(block(hall.side, lip, (level - 0.1, level + 1.2), &front));
            if i == 0 {
                solids.extend(row_of_blocks(
                    hall.columns.0,
                    Axis::X,
                    (hall.side.0 + 0.5, hall.side.1 - 0.5),
                    0.4,
                    (post - 0.2, post + 0.2),
                    (0.05, level - 0.15),
                    &column,
                ));
            }
            top += (hall.side.1 - hall.side.0) * (depth - 0.15);
        }
    }
    for &(level, x) in &hall.rear {
        let rows = ((l - 0.1 - x) / 0.95).round() as usize;
        banks.push(stepped_bank(
            (x, l - 0.1),
            rows,
            (level, level + 0.35, 0.4),
            (0.1, w - 0.1),
            &hard,
        ));
        solids.push(block(
            (x - 0.25, x - 0.13),
            (0.1, w - 0.1),
            (level - 0.1, level + 1.2),
            &front,
        ));
        top += (l - 0.1 - x) * (w - 0.2);
    }
    if !banks.is_empty() {
        seating("balcony seats", (m::SEATS, 0.5), top, &mut banks)?;
    }
    if let Some((y, z, organ)) = &hall.organ {
        solids.push(block((0.15, 1.6), *y, *z, organ));
    }
    solids.extend(stalls);
    solids.extend(banks);
    let (count, width, depth, z) = hall.pilasters;
    solids.extend(pilasters_and_ribs(
        hall.size,
        Axis::X,
        hall.side,
        count,
        (width, depth, z),
        (hall.ribs.0, hall.ribs.1, 0.5),
        &column,
        &rib,
    ));
    Ok(solids)
}

pub fn chamber_music_hall() -> Result<Space, Error> {
    // The long axis is x, the stage across the x = 0 end and the listeners facing it (−x).
    let size = v(24.0, 14.0, 9.0);
    let walls = surface(
        "hall walls",
        &[
            relief(m::WOOD_LINING, 0.6, 0.6),
            relief(m::PLASTER, 0.3, 0.6),
            relief(m::GLASS, 0.1, 0.3),
        ],
    )?;
    // The seats that were most of this floor are the stalls' blocks; the aisles are wood.
    let floor = surface("stalls floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let ceiling = surface(
        "hall ceiling",
        &[
            relief(m::PLASTERBOARD, 0.5, 1.0),
            relief(m::WOOD_LINING, 0.5, 1.0),
        ],
    )?;
    let faces = [
        walls.clone(),
        walls.clone(),
        walls.clone(),
        walls,
        floor,
        ceiling,
    ];
    let hall = Concert {
        size,
        stage: (5.0, 0.7),
        choir: None,
        organ: None,
        banks: vec![(6.3, 13.5), (14.7, 21.8)],
        blocks: vec![(1.2, 4.0), (5.2, 8.8), (10.0, 12.8)],
        side: (6.5, 21.5),
        levels: Vec::new(),
        columns: (0, 0.0),
        rear: vec![(4.0, 22.0)],
        pilasters: (9, 0.55, 0.5, (0.05, 6.6)),
        ribs: (10, (8.35, 8.85)),
    };
    let solids = concert_solids(
        &hall,
        [
            surface("stage", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
            surface("gallery front", &[relief(m::WOOD_LINING, 1.0, 0.2)])?,
            surface("pilasters", &[part(m::PLASTER, 1.0, 0.0)])?,
            surface("ceiling ribs", &[part(m::WOOD_LINING, 1.0, 0.0)])?,
        ],
    )?;
    let centre = v(2.75, 7.0, 0.7 + 1.5);
    let spread = v(0.0, 1.75, 0.0);
    Ok(space(
        Room::box_with_prisms(v(0.0, 0.0, 0.0), size, faces, &solids)?,
        (
            sources(centre, centre - spread, centre + spread),
            positions(v(9.0, 9.4, 1.2), v(21.0, 4.6, 1.2)),
        ),
        3.5,
        "unoccupied upholstered seats, empty stage",
        reported(
            Decay::T30,
            recital_range(),
            "DAGA Table 2: two recital halls of 7,700-8,000 m3, a larger class",
        ),
        vec![
            "the long axis is x now, the stage at x = 0: a stage 0.7 m high across the near end",
            "the stalls as six blocks of seats standing to the seat backs' height (0.9 m), between two aisles and either side of a cross aisle, on a wood floor; the seats row over their floor area (about four fifths of their faces, the top) and the hard row over the rest",
            "a rear gallery of two stepped rows at 4 m with its front; the seats row over its seating's area, the hard row over the rest",
            "eighteen wall pilasters and ten ceiling ribs as solids; coffers and recesses still by depth",
            "the listeners sit at the aisles, so that no seat stands within their reach",
        ],
    ))
}

pub fn small_concert_hall() -> Result<Space, Error> {
    // The long axis is x, the stage across the x = 0 end and the listeners facing it (−x).
    let size = v(30.0, 18.0, 11.0);
    // Thin timber panelling over a cavity on the lower walls (the panel absorber row), velour
    // drapes behind the balconies and over a quarter of the rear wall: the seats take less of the
    // sound as solids than they did as a floor blend.
    let walls = surface(
        "hall walls",
        &[
            part(m::PLASTER, 0.29, 1.0),
            part(m::WOOD_LINING, 0.32, 0.8),
            part(m::BASS_TRAP, 0.20, 0.0),
            part(m::VELOUR, 0.09, 0.2),
            part(m::GLASS, 0.1, 0.3),
        ],
    )?;
    let rear = surface(
        "rear wall",
        &[
            part(m::PLASTER, 0.35, 1.0),
            part(m::WOOD_LINING, 0.3, 0.8),
            part(m::VELOUR, 0.25, 0.2),
            part(m::GLASS, 0.1, 0.3),
        ],
    )?;
    // The seats that were most of this floor are the stalls' blocks; the aisles are wood.
    let floor = surface("stalls floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let ceiling = surface(
        "hall ceiling",
        &[part(m::PLASTER, 0.6, 1.2), part(m::WOOD_LINING, 0.4, 1.2)],
    )?;
    let faces = [walls.clone(), rear, walls.clone(), walls, floor, ceiling];
    let hall = Concert {
        size,
        stage: (7.0, 0.9),
        choir: None,
        organ: None,
        banks: vec![(8.4, 18.0), (19.2, 28.8)],
        blocks: vec![(1.7, 5.0), (6.2, 11.8), (13.0, 16.3)],
        side: (9.0, 26.0),
        levels: vec![(5.0, 2.5)],
        columns: (6, 1.2),
        rear: vec![(5.0, 26.4)],
        pilasters: (10, 0.6, 0.55, (6.6, 9.5)),
        ribs: (8, (10.0, 10.45)),
    };
    let solids = concert_solids(
        &hall,
        [
            surface("stage", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
            surface(
                "balcony fronts",
                &[
                    relief(m::PLASTER, 0.6, 0.2),
                    relief(m::WOOD_LINING, 0.4, 0.2),
                ],
            )?,
            surface("columns and pilasters", &[part(m::PLASTER, 1.0, 0.0)])?,
            surface("ceiling ribs", &[part(m::PLASTER, 1.0, 0.0)])?,
        ],
    )?;
    let centre = v(3.85, 9.0, 0.9 + 1.5);
    let spread = v(0.0, 2.25, 0.0);
    Ok(space(
        Room::box_with_prisms(v(0.0, 0.0, 0.0), size, faces, &solids)?,
        (
            sources(centre, centre - spread, centre + spread),
            positions(v(11.25, 12.4, 1.2), v(25.0, 5.6, 1.2)),
        ),
        4.0,
        "unoccupied upholstered seats, empty stage",
        reported(
            Decay::T30,
            recital_range(),
            "DAGA Table 2: two recital halls of 7,700–8,000 m³, a neighbour class",
        ),
        vec![
            "the long axis is x now, the stage at x = 0: a stage 0.9 m high across the near end",
            "the stalls as six blocks of seats standing to the seat backs' height (0.9 m), between two aisles and either side of a cross aisle, on a wood floor; the seats row over their floor area (about four fifths of their faces, the top) and the hard row over the rest",
            "side balconies at 5 m on columns, two rows deep, and a rear balcony of four stepped rows, each with its front; the seats row over their seating's area, the hard row over the rest",
            "pilasters above the balconies and ceiling ribs as solids; coffers still by depth (0.8–1.2 m)",
            "the listeners sit at the aisles, so that no seat stands within their reach",
        ],
    ))
}

pub fn large_shoebox_hall() -> Result<Space, Error> {
    // The long axis is x, the stage across the x = 0 end and the listeners facing it (−x).
    let size = v(50.0, 26.0, 18.0);
    let walls = surface(
        "hall walls",
        &[
            part(m::PLASTER, 0.6, 1.2),
            part(m::WOOD_LINING, 0.3, 0.6),
            part(m::GLASS, 0.1, 0.3),
        ],
    )?;
    // The seats that were most of this floor are the stalls' blocks; the aisles are wood.
    let floor = surface("stalls floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let ceiling = surface("hall ceiling", &[part(m::PLASTER, 1.0, 1.5)])?;
    let stage_wall = surface(
        "organ wall",
        &[part(m::PLASTER, 0.6, 0.6), part(m::WOOD_LINING, 0.4, 0.6)],
    )?;
    let faces = [
        stage_wall,
        walls.clone(),
        walls.clone(),
        walls.clone(),
        floor,
        ceiling,
    ];
    let hall = Concert {
        size,
        stage: (12.0, 1.1),
        choir: Some((3.4, 4)),
        organ: Some((
            (7.0, 19.0),
            (7.0, 15.5),
            surface(
                "organ case",
                &[part(m::WOOD_LINING, 0.5, 0.0), part(m::HARD, 0.5, 0.5)],
            )?,
        )),
        banks: vec![(13.0, 28.4), (29.6, 48.6)],
        blocks: vec![(2.0, 7.6), (8.8, 17.2), (18.4, 24.0)],
        side: (13.0, 44.0),
        levels: vec![(7.0, 3.5), (11.5, 2.3)],
        columns: (9, 1.4),
        rear: vec![(7.0, 44.6), (11.5, 46.8)],
        pilasters: (14, 0.7, 0.6, (8.6, 11.0)),
        ribs: (10, (16.9, 17.4)),
    };
    let solids = concert_solids(
        &hall,
        [
            surface("stage", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
            surface(
                "balcony fronts",
                &[
                    relief(m::PLASTER, 0.7, 0.2),
                    relief(m::WOOD_LINING, 0.3, 0.2),
                ],
            )?,
            surface("columns and pilasters", &[part(m::PLASTER, 1.0, 0.0)])?,
            surface("ceiling ribs", &[part(m::PLASTER, 1.0, 0.0)])?,
        ],
    )?;
    let centre = v(6.6, 13.0, 1.1 + 1.5);
    let spread = v(0.0, 3.25, 0.0);
    Ok(space(
        Room::box_with_prisms(v(0.0, 0.0, 0.0), size, faces, &solids)?,
        (
            sources(centre, centre - spread, centre + spread),
            positions(v(18.75, 17.8, 1.2), v(42.5, 8.2, 1.2)),
        ),
        7.0,
        "unoccupied upholstered seats, empty stage",
        reported(
            Decay::T30,
            shoebox_range(),
            "DAGA Table 2: seven shoebox halls of 10,000–18,780 m³, a smaller class",
        ),
        vec![
            "the long axis is x now, the stage at x = 0: a stage 1.1 m high across the near end, a choir's four stepped rows at its back and an organ case on the wall above them",
            "the stalls as six blocks of seats standing to the seat backs' height (0.9 m), between two aisles and either side of a cross aisle, on a wood floor; the seats row over their floor area (about four fifths of their faces, the top) and the hard row over the rest",
            "two tiers of side balconies at 7 and 11.5 m, the lower on columns, and two rear balconies of stepped rows, each with its front; the seats row over their seating's area, the hard row over the rest",
            "pilasters between the balconies and ceiling ribs as solids; statues and coffers still by depth (0.6–1.5 m)",
            "the listeners sit at the aisles, so that no seat stands within their reach",
        ],
    ))
}

pub fn vineyard_hall() -> Result<Space, Error> {
    let size = v(36.0, 40.0, 17.0);
    let walls = surface(
        "hall walls",
        &[
            part(m::WOOD_LINING, 0.4, 1.2),
            part(m::PLASTER, 0.5, 1.2),
            part(m::GLASS, 0.1, 0.3),
        ],
    )?;
    // The seats that were most of this floor are the terraces below; the aisles between them are
    // wood.
    let floor = surface("floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    // The tented ceiling carries resonators (perforated timber boxes) over a seventh of its area.
    let ceiling = surface(
        "tented ceiling",
        &[
            part(m::PLASTER, 0.5, 1.2),
            part(m::WOOD_LINING, 0.36, 1.2),
            part(m::PERFORATED_WOOD, 0.14, 0.6),
        ],
    )?;
    let stage = surface("stage", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let riser = surface("stage risers", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let canopy = surface("canopy", &[part(m::WOOD_LINING, 1.0, 0.1)])?;
    let hard = surface("hard", &[part(m::HARD, 1.0, 0.0)])?;
    // The stage stands in the room (the long axis is y, the listeners in front of it face −y);
    // terraces of seats rise around it, each a block standing on the floor to its seat backs'
    // height: two choir terraces behind the stage and one in each front corner, a block either
    // side of the stage, the stalls in front of it either side of an aisle, a middle terrace, a
    // rear terrace with a stepped aisle up its middle and one in each rear corner, and on each
    // side a terrace of five steps rising to the wall.
    let terraces = [
        ((9.9, 26.1), (1.0, 4.5), 2.0),
        ((9.9, 26.1), (5.2, 7.2), 1.2),
        ((1.0, 8.8), (1.0, 4.5), 2.4),
        ((27.2, 35.0), (1.0, 4.5), 2.4),
        ((9.9, 11.6), (8.0, 18.0), 0.9),
        ((24.4, 26.1), (8.0, 18.0), 0.9),
        ((9.9, 16.4), (19.5, 26.5), 0.9),
        ((17.6, 26.1), (19.5, 26.5), 0.9),
        ((9.9, 26.1), (27.2, 31.5), 2.2),
        ((9.9, 18.9), (32.2, 39.0), 3.6),
        ((20.1, 26.1), (32.2, 39.0), 3.6),
        ((1.0, 8.8), (35.3, 39.0), 3.2),
        ((27.2, 35.0), (35.3, 39.0), 3.2),
    ];
    let mut seats: Vec<Prism> = terraces
        .iter()
        .map(|&(x, y, z)| block(x, y, (0.0, z), &hard))
        .collect();
    let mut area: f64 = terraces
        .iter()
        .map(|&(x, y, _)| (x.1 - x.0) * (y.1 - y.0))
        .sum();
    for (outer, inner) in [(1.0, 8.8), (35.0, 27.2)] {
        let step = (inner - outer) / 5.0;
        let mut section = vec![(outer, 0.0), (inner, 0.0)];
        for k in 0..5 {
            let z = 1.0 + 0.7 * k as f64;
            section.push((inner - step * k as f64, z));
            section.push((inner - step * (k + 1) as f64, z));
        }
        seats.push(Prism {
            section,
            y: (5.2, 34.6),
            material: hard.clone(),
        });
        area += (inner - outer).abs() * 29.4;
    }
    seating("terraces", (m::SEATS, 0.5), area, &mut seats)?;
    // Upper terraces of three rows along both side walls, 6 m up, each with its front.
    let front = surface("terrace fronts", &[relief(m::WOOD_LINING, 1.0, 0.2)])?;
    let mut upper = Vec::new();
    for (wall, edge, lip) in [(0.1, 3.4, (3.45, 3.57)), (35.9, 32.6, (32.43, 32.55))] {
        upper.push(stepped_bank(
            (edge, wall),
            3,
            (6.0, 6.35, 0.4),
            (6.0, 34.0),
            &hard,
        ));
        seats.push(block(lip, (6.0, 34.0), (5.9, 7.2), &front));
    }
    seating(
        "upper terraces",
        (m::SEATS, 0.5),
        2.0 * 3.3 * 28.0,
        &mut upper,
    )?;
    seats.extend(upper);
    let mut solids = vec![
        block((12.0, 24.0), (8.0, 18.0), (0.0, 1.0), &stage),
        block((13.0, 23.0), (8.4, 9.6), (1.04, 1.44), &riser),
        block((14.0, 22.0), (9.8, 11.0), (1.04, 1.24), &riser),
        // The rear terrace's aisle, stepped: its treads' mean height.
        block((18.95, 20.05), (32.2, 39.0), (0.0, 2.7), &hard),
    ];
    // A canopy of three reflectors over the stage.
    for x in [(12.5, 16.0), (16.2, 19.8), (20.0, 23.5)] {
        solids.push(block(x, (8.5, 17.5), (12.0, 12.2), &canopy));
    }
    solids.extend(seats);
    let faces = [
        walls.clone(),
        walls.clone(),
        walls.clone(),
        walls,
        floor,
        ceiling,
    ];
    let centre = v(18.0, 13.0, 2.5);
    let spread = v(3.0, 0.0, 0.0);
    Ok(space(
        Room::box_with_prisms(v(0.0, 0.0, 0.0), size, faces, &solids)?,
        (
            sources(centre, centre + spread, centre - spread),
            positions(v(17.0, 23.0, 1.2), v(19.5, 35.5, 3.9)),
        ),
        5.0,
        "unoccupied upholstered seats, empty stage",
        reported(
            Decay::T30,
            mid((1.56, 3.28)),
            "Neal–Vigeant §4.1: unoccupied halls of every shape, hall-average mid-band T30 over 23 configurations",
        ),
        vec![
            "the stage stands in the room with two timber risers and a canopy of three reflectors above it",
            "the seating as terraces standing on the floor to their seat backs' height: choir terraces behind the stage and in the front corners, blocks beside the stage, the stalls in front of it, a middle and a rear terrace, terraces in the rear corners and one of five steps on each side; the seats row over their floor area, the hard row over the rest",
            "upper terraces of three rows along both side walls at 6 m, each with its front; the seats row over their seating's area, the hard row over the rest",
            "resonators of perforated timber over a seventh of the tented ceiling",
            "the near listener sits at the stalls' aisle, the far at the rear terrace's stepped aisle",
            "terrace fronts' mouldings and the tented ceiling by depth (1.2 m)",
        ],
    ))
}

pub fn fan_auditorium() -> Result<Space, Error> {
    // The seats that were most of this floor are the blocks below; the floor is the aisles'.
    let floor = surface("floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    // The seats take less of the sound as solids than they did as a floor blend: acoustic tiles
    // over the rear of the ceiling, panel absorbers low on the walls and drapes take it instead.
    let ceiling = surface(
        "ceiling",
        &[
            relief(m::PLASTERBOARD, 0.35, 0.8),
            relief(m::WOOD_LINING, 0.3, 0.8),
            part(m::MINERAL_BOARD, 0.35, 0.0),
        ],
    )?;
    let walls = surface(
        "walls",
        &[
            relief(m::PLASTER, 0.15, 0.5),
            relief(m::WOOD_LINING, 0.25, 0.5),
            part(m::BASS_TRAP, 0.15, 0.0),
            part(m::VELOUR, 0.45, 0.2),
        ],
    )?;
    let plan = [(0.0, 10.0), (30.0, 0.0), (30.0, 34.0), (0.0, 24.0)];
    let room = under_sloping_ceiling(&plan, (8.0, 0.13, 0.0), [floor, ceiling, walls])?;
    let stage = surface("stage", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let hard = surface("hard", &[part(m::HARD, 1.0, 0.0)])?;
    // A stage 1 m high across the narrow end; the seats as blocks to their backs' height in three
    // bands widening with the fan, between two aisles and either side of two cross aisles.
    let mut solids = vec![block((0.1, 6.0), (10.3, 23.7), (0.05, 1.0), &stage)];
    let across = |outer: (f64, f64)| [(outer.0, 14.0), (15.2, 18.8), (20.0, outer.1)];
    let mut seats = Vec::new();
    let mut top = 0.0;
    for (x, outer) in [
        ((8.0, 15.0), (7.7, 26.3)),
        ((16.0, 22.5), (5.0, 29.0)),
        ((23.5, 29.8), (2.5, 31.5)),
    ] {
        for y in across(outer) {
            seats.push(block(x, y, (0.05, 0.9), &hard));
            top += (x.1 - x.0) * (y.1 - y.0);
        }
    }
    seating("seats", (m::SEATS, 0.45), top, &mut seats)?;
    solids.extend(seats);
    let centre = v(4.0, 17.0, 1.0 + 1.5);
    let spread = v(0.0, 2.5, 0.0);
    Ok(space(
        room.with_solids(&solids)?,
        (
            sources(centre, centre - spread, centre + spread),
            positions(v(12.0, 14.6, 1.2), v(26.0, 19.4, 1.2)),
        ),
        3.0,
        "unoccupied upholstered seats",
        reported(
            Decay::T30,
            mid((0.8, 1.2)),
            "survey row 14: cinema and lecture-theatre range, 0.8–1.2 s (a design guide)",
        ),
        vec![
            "a fan plan widening from the stage under a ceiling rising from 8 m to 12 m; a stage 1 m high at the narrow end",
            "the seats as nine blocks to their backs' height in three bands widening with the fan, between two aisles and either side of two cross aisles; the seats row over their top area, the hard row over the rest",
            "acoustic tiles over seven twentieths of the ceiling, drapes over nine twentieths of the walls and panel absorbers (the panel absorber row) over three twentieths",
            "the listeners sit at the aisles, so that no seat stands within their reach",
        ],
    ))
}

pub fn cinema() -> Result<Space, Error> {
    let size = v(26.0, 18.0, 10.0);
    // The seats that were most of the rake are the stadium's blocks below; the floor is the flat
    // front and the aisles' foot.
    let floor = surface("front floor", &[part(m::CARPET, 1.0, 0.01)])?;
    // Panel absorbers low on the walls take the bass the seats took as a floor blend.
    let walls = surface(
        "walls",
        &[
            part(m::VELOUR, 0.35, 0.1),
            part(m::GLASS_WOOL, 0.15, 0.0),
            part(m::BASS_TRAP, 0.3, 0.0),
            part(m::PLASTERBOARD, 0.20, 0.0),
        ],
    )?;
    let ceiling = surface(
        "ceiling",
        &[
            part(m::GLASS_WOOL, 0.2, 0.0),
            part(m::PLASTERBOARD, 0.8, 0.0),
        ],
    )?;
    // The screen is acoustically open: what the room meets is the absorbent wall behind it.
    let screen = surface(
        "screen wall",
        &[part(m::GLASS_WOOL, 0.6, 0.0), part(m::HARD, 0.4, 0.0)],
    )?;
    let steps = surface("aisle steps", &[part(m::CARPET, 1.0, 0.01)])?;
    let hard = surface("hard", &[part(m::HARD, 1.0, 0.0)])?;
    // Stadium seating: fifteen rows 1.19 m apart, each 0.3 m above the last, from x = 8 to the
    // back wall, as three blocks of seats standing to their backs' height (0.9 m above each row)
    // between two aisles whose steps are the rows' floors.
    let rows = 15;
    let rake = (8.0, 25.9);
    let pitch = (rake.1 - rake.0) / rows as f64;
    let blocks = [(0.15, 4.15), (5.45, 12.55), (13.85, 17.85)];
    let mut seats: Vec<Prism> = blocks
        .iter()
        .map(|&y| stepped_bank(rake, rows, (0.0, 1.2, 0.3), y, &hard))
        .collect();
    let width: f64 = blocks.iter().map(|y| y.1 - y.0).sum();
    seating(
        "stadium seats",
        (m::SEATS, 0.4),
        (rake.1 - rake.0) * width,
        &mut seats,
    )?;
    let mut solids = seats;
    for y in [(4.25, 5.35), (12.65, 13.75)] {
        solids.push(stepped_bank(rake, rows, (0.0, 0.3, 0.3), y, &steps));
    }
    // A listener's ears are 1.2 m above the row's floor.
    let ear = |x: f64| 0.3 + 0.3 * ((x - rake.0) / pitch).floor() + 1.2;
    let faces = [screen, walls.clone(), walls.clone(), walls, floor, ceiling];
    Ok(space(
        Room::box_with_prisms(v(0.0, 0.0, 0.0), size, faces, &solids)?,
        (
            sources(v(1.0, 9.0, 4.0), v(1.0, 4.0, 4.0), v(1.0, 14.0, 4.0)),
            positions(v(13.0, 4.8, ear(13.0)), v(23.0, 13.2, ear(23.0))),
        ),
        2.0,
        "unoccupied seats",
        reported(
            Decay::T30,
            mid((0.8, 1.2)),
            "survey row 14: cinema and lecture-theatre range, 0.8–1.2 s (a design guide)",
        ),
        vec![
            "the sources stand for the loudspeakers behind the screen; the screen is acoustically open, the wall behind it absorbent",
            "stadium seating of fifteen rows (0.3 m a row) as three blocks of seats standing to their backs' height between two stepped aisles; the seats row over the seating's area, the hard row over the rest",
            "panel absorbers (the panel absorber row) over three tenths of the walls",
            "the listeners sit at the aisles, 1.2 m above their row's floor",
        ],
    ))
}

pub fn drama_theatre() -> Result<Space, Error> {
    let region = |plan: Vec<(f64, f64)>, materials: [Material; 3], height: f64| Region {
        plan,
        materials,
        height,
    };
    // The flown scenery, the masking and the stage itself are solids now; the fly tower keeps its
    // brick, the fly galleries' timber and the drapes stored against its walls.
    let stage = [
        surface("stage floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
        surface(
            "grid",
            &[part(m::BRICK, 0.6, 1.0), part(m::WOOD_LINING, 0.4, 1.0)],
        )?,
        surface(
            "stage walls",
            &[
                part(m::WOOD_LINING, 0.4, 0.0),
                part(m::BRICK, 0.4, 0.0),
                part(m::VELOUR, 0.2, 0.5),
            ],
        )?,
    ];
    let arch = [
        surface("forestage", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
        surface("proscenium soffit", &[part(m::PLASTER, 1.0, 0.0)])?,
        surface("proscenium", &[part(m::PLASTER, 1.0, 0.0)])?,
    ];
    // The seats that were most of this floor are the raked stalls and the circle below; the
    // floor is the cross-over in front of them.
    let house = [
        surface("house floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
        surface(
            "auditorium ceiling",
            &[
                relief(m::PLASTERBOARD, 0.6, 0.5),
                relief(m::WOOD_LINING, 0.4, 0.5),
            ],
        )?,
        surface(
            "auditorium walls",
            &[
                relief(m::WOOD_LINING, 0.45, 0.5),
                part(m::VELOUR, 0.30, 0.1),
                relief(m::PLASTER, 0.25, 0.5),
            ],
        )?,
    ];
    let room = Room::stepped_regions(&[
        region(
            vec![
                (0.0, 0.0),
                (12.0, 0.0),
                (12.0, 5.0),
                (12.0, 15.0),
                (12.0, 20.0),
                (0.0, 20.0),
            ],
            stage,
            20.0,
        ),
        region(
            vec![(12.0, 5.0), (13.0, 5.0), (13.0, 15.0), (12.0, 15.0)],
            arch,
            8.0,
        ),
        region(
            vec![
                (13.0, 1.0),
                (32.0, 1.0),
                (32.0, 19.0),
                (13.0, 19.0),
                (13.0, 15.0),
                (13.0, 5.0),
            ],
            house,
            11.0,
        ),
    ])?;
    let boards = surface("stage", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let scenery = surface(
        "flown scenery",
        &[part(m::VELOUR, 0.4, 0.0), part(m::HARD, 0.6, 0.0)],
    )?;
    let masking = surface("masking", &[part(m::VELOUR, 1.0, 0.2)])?;
    let front = surface("circle front", &[relief(m::WOOD_LINING, 1.0, 0.2)])?;
    let hard = surface("hard", &[part(m::HARD, 1.0, 0.0)])?;
    // The stage 1 m above the house floor and its forestage through the proscenium.
    let mut solids = vec![
        block((0.1, 11.85), (0.1, 19.9), (0.05, 1.0), &boards),
        block((11.95, 15.0), (5.1, 14.9), (0.05, 1.0), &boards),
    ];
    // Masking legs either side of the stage, a border behind the proscenium, and four cloths
    // flown out above the arch's height.
    for x in [2.5, 5.0, 7.5, 10.6] {
        for y in [(1.0, 3.6), (16.4, 19.0)] {
            solids.push(block((x, x + 0.1), y, (1.1, 8.5), &masking));
        }
    }
    solids.push(block((11.2, 11.3), (2.0, 18.0), (8.8, 10.5), &masking));
    for x in [1.5, 4.0, 6.5, 9.0] {
        solids.push(block((x, x + 0.1), (2.0, 18.0), (11.0, 19.0), &scenery));
    }
    // The stalls raked in sixteen rows either side of an aisle whose steps sit lower than the
    // seats' tops, and a circle of five rows over the rear stalls with its front.
    let mut seats = vec![
        stepped_bank((16.0, 31.9), 16, (0.05, 0.9, 0.24), (1.1, 10.1), &hard),
        stepped_bank((16.0, 31.9), 16, (0.05, 0.9, 0.24), (11.5, 18.9), &hard),
    ];
    let mut circle = vec![stepped_bank(
        (26.0, 31.9),
        5,
        (6.5, 6.9, 0.4),
        (1.1, 18.9),
        &hard,
    )];
    seating("stalls seats", (m::SEATS, 0.5), 15.9 * 16.4, &mut seats)?;
    seating("circle seats", (m::SEATS, 0.5), 5.9 * 17.8, &mut circle)?;
    solids.extend(seats);
    solids.extend(circle);
    solids.push(stepped_bank(
        (16.0, 31.9),
        16,
        (0.05, 0.3, 0.24),
        (10.2, 11.4),
        &boards,
    ));
    solids.push(block((25.6, 25.75), (1.1, 18.9), (6.4, 7.6), &front));
    let centre = v(9.5, 10.0, 1.0 + 1.5);
    let spread = v(0.0, 2.5, 0.0);
    // The listeners sit on the aisle's steps, 1.2 m above them.
    let step = |x: f64| 0.3 + 0.24 * ((x - 16.0) / (15.9 / 16.0)).floor();
    Ok(space(
        room.with_solids(&solids)?,
        (
            sources(centre, centre - spread, centre + spread),
            positions(
                v(18.4, 10.8, step(18.4) + 1.2),
                v(29.5, 10.8, step(29.5) + 1.2),
            ),
        ),
        3.0,
        "unoccupied, scenery flown",
        reported(
            Decay::T30,
            mid((0.9, 1.3)),
            "estimate: a drama theatre, drier than the opera houses' 1.26–2.15 s mid-band (research notes §12)",
        ),
        vec![
            "a stage house 20 m high behind a 10 m proscenium, a rectangular auditorium 11 m high; the stage stands 1 m above the house floor, its forestage through the arch",
            "masking legs either side of the stage, a border behind the proscenium and four cloths flown out above the arch's height, as solids",
            "the stalls raked in sixteen rows (0.24 m a row) either side of a stepped aisle, and a circle of five rows over the rear stalls with its front; the seats row over their seating's area, the hard row over the rest",
            "the listeners sit on the aisle's steps, 1.2 m above them",
        ],
    ))
}

pub fn lecture_theatre() -> Result<Space, Error> {
    // The ceiling is level now at the old slope's top, so that the raked rows can stand on the
    // floor; the volume is near the old one's.
    let size = v(16.0, 14.0, 7.5);
    // The seats and desks that were most of the rake are the blocks below; the floor is the flat
    // front and the aisles' foot.
    let floor = surface("front floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let walls = surface(
        "walls",
        &[
            part(m::PLASTER, 0.4, 0.3),
            part(m::PERFORATED_WOOD, 0.2, 0.05),
            part(m::WOOD_LINING, 0.3, 0.3),
            part(m::GLASS, 0.1, 0.0),
        ],
    )?;
    let ceiling = surface(
        "ceiling",
        &[
            part(m::PLASTERBOARD, 0.55, 0.0),
            part(m::MINERAL_BOARD, 0.45, 0.0),
        ],
    )?;
    let board = surface(
        "front wall",
        &[part(m::WOOD_LINING, 0.5, 0.0), part(m::HARD, 0.5, 0.0)],
    )?;
    let steps = surface("aisle steps", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let hard = surface("hard", &[part(m::HARD, 1.0, 0.0)])?;
    // Thirteen rows 0.92 m apart, each 0.28 m above the last, from x = 4 to the back wall: three
    // blocks of tip-up seats and desks standing to their backs' height (0.9 m above each row)
    // between two aisles whose steps are the rows' floors.
    let rows = 13;
    let rake = (4.0, 15.9);
    let pitch = (rake.1 - rake.0) / rows as f64;
    let blocks = [(0.15, 3.35), (4.55, 9.45), (10.65, 13.85)];
    let mut seats: Vec<Prism> = blocks
        .iter()
        .map(|&y| stepped_bank(rake, rows, (0.0, 1.18, 0.28), y, &hard))
        .collect();
    // The seats row and the pews row (the desks) over the seating's area, five parts to three, as
    // the rake's blend had them; the hard row over the rest.
    let width: f64 = blocks.iter().map(|y| y.1 - y.0).sum();
    let faces: f64 = seats.iter().map(prism_area).sum();
    let share = (rake.1 - rake.0) * width / faces;
    let material = surface(
        "seats and desks",
        &[
            part(m::MEDIUM_SEATS, 0.625 * share, 0.5),
            part(m::PEWS, 0.375 * share, 0.5),
            part(m::HARD, 1.0 - share, 0.5),
        ],
    )?;
    for solid in seats.iter_mut() {
        solid.material = material.clone();
    }
    let mut solids = seats;
    for y in [(3.45, 4.45), (9.55, 10.55)] {
        solids.push(stepped_bank(rake, rows, (0.0, 0.28, 0.28), y, &steps));
    }
    // A listener's ears are 1.2 m above the row's floor.
    let ear = |x: f64| 0.28 + 0.28 * ((x - rake.0) / pitch).floor() + 1.2;
    let faces = [board, walls.clone(), walls.clone(), walls, floor, ceiling];
    Ok(space(
        Room::box_with_prisms(v(0.0, 0.0, 0.0), size, faces, &solids)?,
        (
            sources(v(1.5, 7.0, 1.6), v(1.5, 4.5, 1.6), v(1.5, 9.5, 1.6)),
            positions(v(8.0, 3.95, ear(8.0)), v(14.0, 10.05, ear(14.0))),
        ),
        2.5,
        "unoccupied seats",
        reported(
            Decay::T30,
            mid((0.8, 1.2)),
            "survey row 14: cinema and lecture-theatre range, 0.8–1.2 s (a design guide)",
        ),
        vec![
            "thirteen raked rows (0.28 m a row) of tip-up seats and desks as three blocks standing to their backs' height between two stepped aisles; the medium upholstered seats and pews rows over the seating's area, five parts to three, the hard row over the rest",
            "a board wall at the front; perforated wood panels on a fifth of the walls, pilasters by depth (0.3 m); the ceiling level at 7.5 m",
            "the listeners sit at the aisles, 1.2 m above their row's floor",
        ],
    ))
}

pub fn church_scoring_stage() -> Result<Space, Error> {
    let floor = surface("floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    // The piers between the windows are solids now; mouldings and window reveals stay as depth.
    let walls = surface(
        "walls",
        &[
            relief(m::PLASTER, 0.5, 0.5),
            relief(m::BRICK, 0.3, 0.5),
            relief(m::LEADED_GLAZING, 0.1, 0.3),
            part(m::VELOUR, 0.1, 0.5),
        ],
    )?;
    // The trusses' tie beams and collars are solids now; rafters, purlins and boarding stay as
    // depth.
    let roof = surface(
        "open roof",
        &[
            relief(m::WOOD_LINING, 0.6, 0.6),
            relief(m::PLASTER, 0.4, 0.6),
        ],
    )?;
    let section = [
        ((0.0, 0.0), 0),
        ((20.0, 0.0), 1),
        ((20.0, 13.0), 2),
        ((10.0, 19.0), 2),
        ((0.0, 13.0), 1),
    ];
    let room = swept(Axis::X, &section, 38.0, 1, vec![floor, walls, roof])?;
    let timber = surface("roof timbers", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let pier = surface("piers", &[relief(m::PLASTER, 1.0, 0.2)])?;
    let boards = surface("chancel and gallery", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let front = surface("gallery front", &[relief(m::WOOD_LINING, 1.0, 0.2)])?;
    let organ = surface(
        "organ case",
        &[part(m::WOOD_LINING, 0.5, 0.0), part(m::HARD, 0.5, 0.5)],
    )?;
    // The chancel's raised floor at the east end (x = 0), the west gallery on two columns with
    // its front and the organ case on it.
    let mut solids = vec![
        block((0.1, 6.0), (0.1, 19.9), (0.05, 0.6), &boards),
        block((33.5, 37.9), (0.1, 19.9), (4.5, 5.0), &boards),
        block((33.2, 33.35), (0.1, 19.9), (4.4, 5.6), &front),
        block((34.5, 37.8), (5.0, 15.0), (5.1, 11.5), &organ),
    ];
    for y in [(6.0, 6.5), (13.5, 14.0)] {
        solids.push(block((32.6, 33.1), y, (0.05, 4.35), &pier));
    }
    // Seven bays: a pier on each wall between the windows, and a truss over each pier with its
    // tie beam at the wall head and a collar higher up.
    for k in 0..6 {
        let x = 6.3 + 4.6 * k as f64;
        for y in [(0.08, 0.68), (19.32, 19.92)] {
            solids.push(block((x, x + 0.7), y, (0.05, 12.3), &pier));
        }
        solids.push(block(
            (x + 0.2, x + 0.5),
            (0.9, 19.1),
            (12.4, 12.8),
            &timber,
        ));
        solids.push(block(
            (x + 0.2, x + 0.5),
            (5.6, 14.4),
            (15.5, 15.8),
            &timber,
        ));
    }
    Ok(space(
        room.with_solids(&solids)?,
        (
            sources(v(10.0, 10.0, 1.4), v(10.0, 6.5, 1.4), v(10.0, 13.5, 1.4)),
            positions(v(16.0, 9.6, 3.0), v(31.0, 10.6, 4.0)),
        ),
        7.0,
        "empty, curtains over a tenth of the walls",
        reported(
            Decay::T30,
            mid((3.0, 7.5)),
            "survey row 8 [23], a trade report: a scoring stage in a converted church, variable 3–7.5 s",
        ),
        vec![
            "a gabled nave 38 m long under an open timber roof: six trusses' tie beams and collars as solids, rafters and boarding by depth (0.6 m)",
            "piers between the windows on both walls, the chancel's raised floor at the east end, and the west gallery on two columns with its front and the organ case on it",
            "the near position is a tree above the conductor, the far a pair of room microphones",
        ],
    ))
}

pub fn small_scoring_stage() -> Result<Space, Error> {
    let size = v(24.0, 16.0, 8.5);
    // The portal frames' columns and rafters are solids now; the irregular panels between them
    // stay as depth.
    let walls = surface(
        "walls",
        &[
            relief(m::WOOD_LINING, 0.25, 0.6),
            relief(m::PLASTER, 0.30, 0.6),
            part(m::VELOUR, 0.45, 0.2),
        ],
    )?;
    // The control room's window is a fifth of the far end wall, 1 m up.
    let window_wall = surface(
        "control room wall",
        &[
            relief(m::WOOD_LINING, 0.15, 0.6),
            relief(m::PLASTER, 0.20, 0.6),
            part(m::VELOUR, 0.45, 0.2),
            part(m::PLATE_GLASS, 0.2, 0.0),
        ],
    )?;
    let floor = surface("floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let ceiling = surface(
        "ceiling",
        &[
            relief(m::PLASTER, 0.50, 0.6),
            part(m::GLASS_WOOL, 0.35, 0.0),
            relief(m::WOOD_LINING, 0.15, 0.6),
        ],
    )?;
    let frame = surface("portal frames", &[part(m::HARD, 1.0, 0.0)])?;
    // An isolation booth in a corner: plasterboard walls, a glazed front and its roof.
    let booth = surface(
        "isolation booth",
        &[
            part(m::PLASTERBOARD, 0.7, 0.0),
            part(m::PLATE_GLASS, 0.3, 0.0),
        ],
    )?;
    let mut solids = vec![block((19.6, 23.9), (12.0, 15.9), (0.0, 2.9), &booth)];
    solids.extend(pilasters_and_ribs(
        size,
        Axis::X,
        (1.0, 18.8),
        5,
        (0.4, 0.3, (0.05, 7.6)),
        (5, (7.7, 8.3), 0.3),
        &frame,
        &frame,
    ));
    let (sources, positions) = layout(size);
    let faces = [
        walls.clone(),
        window_wall,
        walls.clone(),
        walls,
        floor,
        ceiling,
    ];
    Ok(space(
        Room::box_with_prisms(v(0.0, 0.0, 0.0), size, faces, &solids)?,
        (sources, positions),
        3.5,
        "empty stage, curtains over 45 % of the walls",
        reported(
            Decay::T30,
            mid((1.0, 1.3)),
            "Murphy 2013: a converted shooting stage of 4,530 m³, 1.0–1.3 s mid-band in prose",
        ),
        vec![
            "a converted shooting stage: five steel portal frames (columns on both long walls and rafters under the roof) as solids, an isolation booth in a corner, the control room's window as a fifth of the far end wall",
            "irregular wall and ceiling panels by characteristic depth (0.6 m), movable curtains",
        ],
    ))
}
