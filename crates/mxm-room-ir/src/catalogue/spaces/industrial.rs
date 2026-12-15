use super::*;

pub fn concrete_stairwell() -> Result<Space, Error> {
    const STOREY: f64 = 3.1;
    const SLAB: f64 = 0.25;
    let concrete = surface("painted concrete", &[part(m::HARD, 1.0, 0.0)])?;
    // The far end wall holds a window over each half-landing, 1.0 by 1.2 m.
    let end_wall = surface(
        "end wall and stair windows",
        &[part(m::HARD, 0.9, 0.0), part(m::GLASS, 0.1, 0.0)],
    )?;
    let flight = surface("stair flights", &[part(m::HARD, 1.0, 0.17)])?;
    let landing = surface("landings", &[part(m::HARD, 1.0, 0.0)])?;
    // A dog-leg stair in the measured shaft: floors every 3.1 m, each with a landing 2.7 m deep at
    // the door end (x = 0), a half-landing 1.5 m deep at the far end, and between them two flights
    // of nine risers on a 2.4 m going (33°), one up each half of the width either side of a 0.3 m
    // well. Each flight is its 0.25 m waist slab, the steps by depth; the ground flight starts at
    // the floor.
    let (foot, head) = (2.8, 5.2);
    let lanes = [(0.05, 1.34), (1.64, 2.93)];
    let rise = STOREY / 2.0;
    let mut prisms = Vec::new();
    for k in 0..6 {
        let z0 = rise * f64::from(k);
        let (from, to, y) = if k % 2 == 0 {
            (foot, head, lanes[0])
        } else {
            (head, foot, lanes[1])
        };
        let section = if k == 0 {
            let toe = foot + (SLAB + 0.05) * (head - foot) / rise;
            vec![(foot, 0.05), (toe, 0.05), (head, rise - SLAB), (head, rise)]
        } else {
            vec![
                (from, z0 - SLAB),
                (to, z0 + rise - SLAB),
                (to, z0 + rise),
                (from, z0),
            ]
        };
        prisms.push(Prism {
            section,
            y,
            material: flight.clone(),
        });
    }
    for level in 1..4 {
        let top = STOREY * f64::from(level);
        let half = top - rise;
        prisms.push(block(
            (head + 0.05, 6.78),
            (0.05, 2.93),
            (half - SLAB, half),
            &landing,
        ));
        prisms.push(block(
            (0.05, foot - 0.05),
            (0.05, 2.93),
            (top - SLAB, top),
            &landing,
        ));
    }
    let room = Room::box_with_prisms(
        v(0.0, 0.0, 0.0),
        v(6.83, 2.98, 12.71),
        [
            concrete.clone(),
            end_wall,
            concrete.clone(),
            concrete.clone(),
            concrete.clone(),
            concrete,
        ],
        &prisms,
    )?;
    Ok(Space {
        room,
        air: Air::standard(),
        // No edge diffraction is rendered, so each listener must see the centre source. Under a
        // landing it is hidden from every floor above, so the loudspeaker stands at the foot of
        // the stair in the well, and the far listener leans over the balustrade of the top
        // landing looking down the well at it: the line between them stays inside the well.
        // Both listeners face +x, so their left is +y.
        sources: sources(v(3.6, 1.49, 1.72), v(3.6, 2.3, 1.72), v(3.6, 0.7, 1.72)),
        positions: positions(v(1.7, 2.3, 1.72), v(2.9, 1.49, 10.8)),
        non_diffuse: true,
        seam_hz: None,
        max_time_s: 9.0,
        occupancy: "empty",
        reference: reported(
            Decay::T30,
            Target::Octaves([Some((5.3, 5.3)), None, None, None, None, None]),
            "Kirsch et al.: one staircase, 5.3 s at 125 Hz (8 kHz end point out of range)",
        ),
        notes: vec![
            "the measured staircase's shaft, 2.98 × 6.83 × 12.71 m: a dog-leg stair of six flights (nine risers on a 2.4 m going) either side of a 0.3 m well, a 2.7 m landing at the door end of each of three upper floors and a half-landing at the far end between them, all floating slabs; the steps by depth (0.17 m)",
            "steel-faced fire doors are the hard row in the painted concrete; the far end wall carries a window over each half-landing (glass over a tenth of it)",
            "the source at the foot of the stair in the well; near: ground floor, 2 m from it as measured, under the first-floor landing; far: at the top landing's balustrade looking down the well, 9 m above the source and in its sight",
        ],
    })
}

pub fn empty_warehouse() -> Result<Space, Error> {
    // A single-span steel portal frame, 40 m across (x) and 60 m long (y), eaves at 9 m and a 6°
    // roof to an 11.1 m ridge: about the released box's volume.
    const SPAN: f64 = 40.0;
    const LENGTH: f64 = 60.0;
    const EAVES: f64 = 9.0;
    const RIDGE: f64 = 11.1;
    let roof_at = |x: f64| EAVES + (RIDGE - EAVES) * (1.0 - (x - 0.5 * SPAN).abs() / (0.5 * SPAN));
    // The frames' columns are solids now; the block piers between them, and the gables' posts,
    // stay by depth.
    let walls = surface(
        "walls",
        &[
            relief(m::BLOCK_PAINTED, 0.7, 0.3),
            part(m::HARD, 0.2, 0.0),
            part(m::GLASS, 0.1, 0.0),
        ],
    )?;
    let floor = surface("floor", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?;
    // The rafters are solids now: what is left by depth is the purlins.
    let roof = surface(
        "roof",
        &[
            part(m::HARD, 0.67, 0.2),
            part(m::GLASS, 0.15, 0.0),
            part(m::GLASS_WOOL, 0.18, 0.0),
        ],
    )?;
    let section = [
        ((0.0, 0.0), 0),
        ((SPAN, 0.0), 1),
        ((SPAN, EAVES), 2),
        ((0.5 * SPAN, RIDGE), 2),
        ((0.0, EAVES), 1),
    ];
    let shell = swept(Axis::Y, &section, LENGTH, 1, vec![floor, walls, roof])?;
    let steel = surface("portal frames and mezzanine", &[part(m::HARD, 1.0, 0.0)])?;
    let office = surface(
        "office block",
        &[
            part(m::BLOCK_PAINTED, 0.55, 0.0),
            part(m::GLASS, 0.25, 0.0),
            part(m::HARD, 0.20, 0.0),
        ],
    )?;
    let mut solids = Vec::new();
    // Seven internal frames at 7.5 m centres: two 610 mm columns inside the cladding and a rafter
    // 0.6 m deep following the roof 8 cm below it, haunched to 1.2 m over its last 4 m at each
    // eave; bracing is left out.
    for k in 1..8 {
        let y = 7.5 * f64::from(k);
        let w = (y - 0.12, y + 0.12);
        solids.push(block((0.1, 0.7), w, (0.05, 7.65), &steel));
        solids.push(block((SPAN - 0.7, SPAN - 0.1), w, (0.05, 7.65), &steel));
        let top = |x: f64| roof_at(x) - 0.08;
        let (a, c, b) = (0.1, 0.5 * SPAN, SPAN - 0.1);
        let (ha, hb) = (a + 4.0, b - 4.0);
        solids.push(Prism {
            section: vec![
                (a, top(a) - 1.2),
                (ha, top(ha) - 0.6),
                (c, top(c) - 0.6),
                (hb, top(hb) - 0.6),
                (b, top(b) - 1.2),
                (b, top(b)),
                (c, top(c)),
                (a, top(a)),
            ],
            y: w,
            material: steel.clone(),
        });
    }
    // A two-storey office block in the far corner, and beside it a steel mezzanine deck on eight
    // legs over the next bay, with its stair.
    solids.push(block((0.1, 12.0), (52.75, 59.9), (0.05, 6.3), &office));
    solids.push(block((0.1, 12.0), (45.2, 52.3), (3.6, 3.9), &steel));
    for x in [0.4, 4.0, 8.0, 11.8] {
        for y in [45.6, 51.9] {
            solids.push(block(
                (x - 0.1, x + 0.1),
                (y - 0.1, y + 0.1),
                (0.05, 3.5),
                &steel,
            ));
        }
    }
    solids.push(Prism {
        section: vec![(12.15, 3.6), (16.97, 0.05), (17.5, 0.05), (12.15, 3.9)],
        y: (46.0, 47.1),
        material: steel.clone(),
    });
    // The sources by the near gable, the listeners down the length.
    Ok(space(
        shell.with_solids(&solids)?,
        (
            sources(v(20.0, 10.8, 1.5), v(23.0, 10.8, 1.5), v(17.0, 10.8, 1.5)),
            positions(v(16.8, 27.0, 1.4), v(23.2, 46.8, 1.6)),
        ),
        10.0,
        "empty",
        reported(
            Decay::T30,
            mid((2.7, 5.1)),
            "Kanev 2021 Table 5: eight enclosed shopping halls without absorbers, a neighbour (no warehouse measurement found)",
        ),
        vec![
            "a 40 m single-span portal frame 60 m long, eaves 9 m, a 6° roof; seven internal frames as solids (two columns and a rafter haunched at the eaves); the block piers between frames and the gable posts (0.3 m) and the purlins (0.2 m) by depth",
            "a two-storey office block in one corner (painted block, a quarter glazed) and a steel mezzanine deck on eight legs beside it, with its stair, as solids",
            "no row for steel: the hard row stands for the frames, the dock and personnel doors and the roof deck; faced insulation between purlins the glass wool row, rooflights the glass row",
        ],
    ))
}

pub fn sawtooth_factory() -> Result<Space, Error> {
    let ends = surface("gable walls", &[relief(m::BLOCK_PAINTED, 1.0, 0.3)])?;
    // The machines that were a fifth of this floor are solids now; pallets of work beside them
    // stay by depth.
    let floor = surface(
        "floor",
        &[
            part(m::CONCRETE_FLOOR, 0.9, 0.0),
            relief(m::WOOD_LINING, 0.1, 1.0),
        ],
    )?;
    let walls = surface(
        "walls",
        &[relief(m::BLOCK_PAINTED, 0.7, 0.3), part(m::GLASS, 0.3, 0.0)],
    )?;
    let roof = surface(
        "roof slopes",
        &[
            relief(m::HARD, 0.55, 0.5),
            part(m::WOOD_LINING, 0.20, 0.0),
            part(m::GLASS_WOOL, 0.25, 0.0),
        ],
    )?;
    let glazing = surface("north lights", &[part(m::GLASS, 1.0, 0.0)])?;
    // Cross-section in (x, z), swept across y: five roof slopes rising 3 m toward −x,
    // a vertical glazed light between each pair.
    let mut section = vec![((0.0, 0.0), 1), ((50.0, 0.0), 2)];
    for tooth in (0..5).rev() {
        let x = 10.0 * tooth as f64;
        section.push(((x + 10.0, 10.0), 3));
        if tooth > 0 {
            section.push(((x, 13.0), 4));
        }
    }
    section.push(((0.0, 13.0), 2));
    let shell = swept(
        Axis::Y,
        &section,
        32.0,
        0,
        vec![ends, floor, walls, roof, glazing],
    )?;
    let steel = surface(
        "columns, valley girders and truss ties",
        &[part(m::HARD, 1.0, 0.0)],
    )?;
    let machine = surface("machine tools", &[part(m::HARD, 1.0, 0.3)])?;
    let mut solids = Vec::new();
    // A valley girder under each gutter, carried on three columns at 8 m centres.
    for valley in [10.0, 20.0, 30.0, 40.0] {
        solids.push(block(
            (valley - 0.3, valley + 0.2),
            (0.3, 31.7),
            (9.15, 9.9),
            &steel,
        ));
        for y in [8.0, 16.0, 24.0] {
            solids.push(block(
                (valley - 0.2, valley + 0.1),
                (y - 0.15, y + 0.15),
                (0.05, 9.05),
                &steel,
            ));
        }
    }
    // The north-light trusses' ties at eaves level, five per bay; their rafters and struts stay
    // in the roof's depth.
    for bay in 0..5 {
        let a = 10.0 * f64::from(bay);
        for k in 1..6 {
            let y = 32.0 * f64::from(k) / 6.0;
            solids.push(block(
                (a + 0.3, a + 9.6),
                (y - 0.1, y + 0.1),
                (9.55, 9.8),
                &steel,
            ));
        }
    }
    // Two rows of machine tools in each bay either side of its aisle, two to a row on each side of
    // an 8 m cross gangway: turning centres, machining centres, a large mill and press brakes.
    const MACHINES: [(f64, f64, f64); 4] = [
        (2.0, 3.6, 2.0),
        (2.6, 2.8, 2.7),
        (3.0, 4.2, 2.8),
        (1.8, 4.0, 3.0),
    ];
    let mut kind = 0;
    for bay in 0..5 {
        let a = 10.0 * f64::from(bay);
        for row in [a + 1.0, a + 5.8] {
            for half in [0.8, 20.0] {
                for slot in [0.4, 5.9] {
                    let (dx, dy, dz) = MACHINES[kind % MACHINES.len()];
                    let y0 = half + slot;
                    solids.push(block(
                        (row, row + dx),
                        (y0, y0 + dy),
                        (0.05, 0.05 + dz),
                        &machine,
                    ));
                    kind += 1;
                }
            }
        }
    }
    Ok(space(
        shell.with_solids(&solids)?,
        (
            sources(v(8.0, 16.0, 1.6), v(8.0, 13.0, 1.6), v(8.0, 19.0, 1.6)),
            positions(v(20.0, 15.0, 1.6), v(42.0, 17.5, 1.6)),
        ),
        6.0,
        "machines, no work",
        reported(
            Decay::T30,
            mid((3.0, 5.0)),
            "estimate: no published measurement",
        ),
        vec![
            "a sawtooth roof of five slopes with four vertical north lights, insulated between purlins (the glass wool row)",
            "a valley girder under each of the four gutters on three steel columns, and the north-light trusses' ties, five per bay, as solids; the trusses' rafters and struts by depth (0.5 m)",
            "forty machine tools as solids in two rows per bay either side of a cross gangway, about a fifth of the floor, the hard row with 0.3 m of detail; pallets of work stay wood lining by depth",
        ],
    ))
}

pub fn aircraft_hangar() -> Result<Space, Error> {
    let size = v(90.0, 70.0, 24.0);
    let walls = surface(
        "walls",
        &[
            relief(m::HARD, 0.45, 0.5),
            part(m::BLOCK_PAINTED, 0.25, 0.0),
            part(m::GLASS, 0.15, 0.0),
            part(m::GLASS_WOOL, 0.15, 0.0),
        ],
    )?;
    // The y = 0 side is the door: steel leaves with glazed panels under the cladding of the door
    // girder.
    let doors = surface(
        "hangar doors",
        &[
            relief(m::HARD, 0.75, 0.3),
            part(m::GLASS, 0.15, 0.0),
            part(m::GLASS_WOOL, 0.10, 0.0),
        ],
    )?;
    let floor = surface("floor", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?;
    // The trusses' chords are solids now; their webs stay by depth.
    let ceiling = surface(
        "roof",
        &[
            relief(m::HARD, 0.65, 3.0),
            part(m::GLASS, 0.15, 0.0),
            part(m::GLASS_WOOL, 0.20, 0.0),
        ],
    )?;
    let steel = surface(
        "door girder, trusses and columns",
        &[part(m::HARD, 1.0, 0.0)],
    )?;
    let annex = surface(
        "workshop annex",
        &[
            part(m::BLOCK_PAINTED, 0.6, 0.0),
            part(m::GLASS, 0.2, 0.0),
            part(m::HARD, 0.2, 0.0),
        ],
    )?;
    let mut solids = Vec::new();
    // The door girder across the 90 m opening, its chords 2 m wide, the door's head at 19 m, and
    // the two posts that carry it at the door's ends.
    for z in [(19.0, 19.8), (23.0, 23.8)] {
        solids.push(block((1.0, 89.0), (0.4, 2.4), z, &steel));
    }
    for x in [(0.1, 0.9), (89.1, 89.9)] {
        solids.push(block(x, (0.1, 2.6), (0.05, 18.9), &steel));
    }
    // Seven roof trusses 3.8 m deep from the door girder to the back wall, each a top and a bottom
    // chord, with a column under its back end.
    for k in 1..8 {
        let x = 11.25 * f64::from(k);
        for z in [(20.0, 20.6), (23.2, 23.8)] {
            solids.push(block((x - 0.3, x + 0.3), (2.8, 69.3), z, &steel));
        }
        solids.push(block(
            (x - 0.4, x + 0.4),
            (69.0, 69.85),
            (0.05, 19.9),
            &steel,
        ));
    }
    // Columns along both side walls.
    for k in 1..6 {
        let y = 11.6 * f64::from(k);
        for x in [(0.1, 0.9), (89.1, 89.9)] {
            solids.push(block(x, (y - 0.4, y + 0.4), (0.05, 23.7), &steel));
        }
    }
    // A two-storey annex of workshops and stores against the back wall.
    solids.push(block((2.0, 40.0), (60.0, 68.8), (0.05, 8.0), &annex));
    Ok(space(
        Room::shoebox(
            size,
            [walls.clone(), walls.clone(), doors, walls, floor, ceiling],
        )?
        .with_solids(&solids)?,
        layout(size),
        18.0,
        "empty",
        reported(
            Decay::T30,
            mid((4.0, 8.0)),
            "estimate: no published measurement",
        ),
        vec![
            "steel doors across the 90 m front with glazed panels, under a door girder (two chords) on two posts; seven roof trusses 3.8 m deep from it to the back wall (top and bottom chords) on back-wall columns, and columns along both side walls, as solids; the trusses' webs by depth (3 m)",
            "a two-storey annex of workshops and stores against the back wall (painted block, glazed and shuttered), as a solid",
            "no row for steel: the hard row stands for the cladding (0.5 m ribs), the doors, the structure and the roof; insulation liners the glass wool row",
            "the render ends at 10 s with a 0.5 s fade; metrics come from the uncapped render",
        ],
    ))
}

pub fn plant_room() -> Result<Space, Error> {
    let size = v(14.0, 9.0, 4.5);
    // The pipe rack and the main duct are solids now; what is left by depth is the pipework and
    // brackets along the walls and the trays and small pipes under the soffit.
    let walls = surface(
        "walls",
        &[
            part(m::BLOCK_PAINTED, 0.60, 0.1),
            part(m::HARD, 0.28, 0.2),
            part(m::MINERAL_BOARD, 0.12, 0.0),
        ],
    )?;
    let floor = surface("floor", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?;
    let ceiling = surface("soffit, trays and pipes", &[part(m::HARD, 1.0, 0.3)])?;
    let plant = surface("plant casings", &[part(m::HARD, 1.0, 0.1)])?;
    let duct = surface("ductwork", &[part(m::HARD, 1.0, 0.0)])?;
    let pipes = surface("pipe rack", &[part(m::HARD, 1.0, 0.2)])?;
    let solids = vec![
        // An air-handling unit along the y = 0 wall, and its supply duct rising from its far end
        // and running along under the soffit to the end wall.
        block((4.0, 9.0), (0.25, 1.75), (0.15, 2.3), &plant),
        Prism {
            section: vec![
                (8.1, 2.4),
                (9.0, 2.4),
                (9.0, 3.6),
                (13.75, 3.6),
                (13.75, 4.3),
                (8.1, 4.3),
            ],
            y: (0.35, 1.35),
            material: duct,
        },
        // A sectional cold-water tank in the corner under the duct.
        block((10.6, 13.6), (0.35, 2.6), (0.3, 2.3), &plant),
        // A horizontal calorifier on its saddles by the end wall.
        cylinder_along_y((12.95, 1.25), 0.6, 10, (3.6, 6.8), &plant),
        // Two floor-standing boilers on their plinth along the y = 9 wall, a pump set beside them,
        // a pressurisation unit, and the flow and return headers on a rack above.
        block((6.8, 8.2), (7.3, 8.75), (0.15, 2.0), &plant),
        block((8.8, 10.2), (7.3, 8.75), (0.15, 2.0), &plant),
        block((10.9, 12.3), (7.6, 8.7), (0.15, 1.0), &plant),
        block((5.2, 6.2), (7.9, 8.7), (0.15, 1.6), &plant),
        block((3.0, 13.6), (8.15, 8.8), (3.0, 3.5), &pipes),
        // The motor control panel against the x = 0 wall, by the door.
        block((0.1, 0.6), (5.8, 8.0), (0.15, 2.15), &plant),
    ];
    Ok(space(
        boxed(size, &walls, floor, ceiling)?.with_solids(&solids)?,
        layout(size),
        5.0,
        "boilers and pumps, idle",
        reported(
            Decay::T30,
            mid((1.2, 2.5)),
            "estimate: no published measurement",
        ),
        vec![
            "an air-handling unit with its supply duct rising and running under the soffit, a sectional cold-water tank, a horizontal calorifier, two boilers, a pump set, a pressurisation unit, a pipe rack of flow and return headers and a control panel, as solids",
            "noise-control panels (the mineral board row) on an eighth of the walls; the doors the hard row; wall pipework, trays and small pipes by depth (0.2–0.3 m)",
            "no row for steel or GRP: the hard row stands for the plant casings, the tank and the ducts",
        ],
    ))
}

pub fn mill_loft() -> Result<Space, Error> {
    const LENGTH: f64 = 40.0;
    const WIDTH: f64 = 14.0;
    const BAYS: u32 = 13;
    const WINDOW: f64 = 1.8;
    const REVEAL: f64 = 0.45;
    let size = v(LENGTH, WIDTH, 4.2);
    // The windows are in their recesses now; what glass is left here is in the end walls.
    let walls = surface(
        "brick walls",
        &[
            part(m::BRICK, 0.88, 0.1),
            part(m::GLASS, 0.07, 0.0),
            part(m::WOOD_LINING, 0.05, 0.0),
        ],
    )?;
    let floor = surface("floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    // The main beams are solids now; the joists between them stay by depth.
    let ceiling = surface(
        "boards on joists",
        &[part(m::WOOD_LINING, 0.7, 0.25), part(m::PLASTER, 0.3, 0.25)],
    )?;
    let recess = || -> Result<[Material; 3], Error> {
        Ok([
            surface("window recess floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
            surface("window head", &[part(m::BRICK, 1.0, 0.0)])?,
            surface(
                "windows and reveals",
                &[
                    part(m::GLASS, 0.47, 0.0),
                    part(m::BRICK, 0.48, 0.0),
                    part(m::WOOD_LINING, 0.05, 0.05),
                ],
            )?,
        ])
    };
    // The plan: a window 1.8 m wide in each of thirteen bays down both long walls, each in a
    // recess 0.45 m deep (the inner reveal of a thick brick wall) with its head at 3.6 m.
    let bay = LENGTH / f64::from(BAYS);
    let centres: Vec<f64> = (0..BAYS).map(|k| bay * (f64::from(k) + 0.5)).collect();
    let mut plan = vec![(0.0, 0.0)];
    for &c in &centres {
        plan.extend([(c - 0.5 * WINDOW, 0.0), (c + 0.5 * WINDOW, 0.0)]);
    }
    plan.extend([(LENGTH, 0.0), (LENGTH, WIDTH)]);
    for &c in centres.iter().rev() {
        plan.extend([(c + 0.5 * WINDOW, WIDTH), (c - 0.5 * WINDOW, WIDTH)]);
    }
    plan.push((0.0, WIDTH));
    let mut regions = vec![Region {
        plan,
        materials: [floor, ceiling, walls],
        height: size.z,
    }];
    for &c in &centres {
        let (a, b) = (c - 0.5 * WINDOW, c + 0.5 * WINDOW);
        regions.push(Region {
            plan: vec![(a, -REVEAL), (b, -REVEAL), (b, 0.0), (a, 0.0)],
            materials: recess()?,
            height: 3.6,
        });
        regions.push(Region {
            plan: vec![
                (a, WIDTH),
                (b, WIDTH),
                (b, WIDTH + REVEAL),
                (a, WIDTH + REVEAL),
            ],
            materials: recess()?,
            height: 3.6,
        });
    }
    let column = surface("cast-iron columns", &[part(m::HARD, 1.0, 0.05)])?;
    // No row for solid timber: the parquet row, wood on a rigid backing, is the nearest.
    let beam = surface("timber beams", &[part(m::PARQUET, 1.0, 0.0)])?;
    // A timber main beam across the floor over each pier, carried on two rows of cast-iron
    // columns that divide the width into three aisles.
    let mut solids = Vec::new();
    for k in 1..BAYS {
        let x = bay * f64::from(k);
        let along = (x - 0.15, x + 0.15);
        solids.push(block(along, (0.1, WIDTH - 0.1), (3.77, 4.15), &beam));
        for y in [WIDTH / 3.0, 2.0 * WIDTH / 3.0] {
            solids.push(block(along, (y - 0.15, y + 0.15), (0.05, 3.72), &column));
        }
    }
    Ok(space(
        Room::stepped_regions(&regions)?.with_solids(&solids)?,
        layout(size),
        4.0,
        "empty floor",
        reported(
            Decay::T30,
            mid((1.5, 2.5)),
            "estimate: no published measurement",
        ),
        vec![
            "a long brick floor of thirteen bays with a window in each bay down both sides, set in a recess 0.45 m deep with its head at 3.6 m; the recess runs to the floor, the brick sill below the glass in its blend",
            "a timber main beam over each pier on two rows of cast-iron columns (three aisles), as solids; the joists and boards between the beams by depth (0.25 m)",
            "the end walls brick with a door and two windows each; the beams' solid timber is the parquet row, the nearest",
        ],
    ))
}

pub fn shipping_container() -> Result<Space, Error> {
    let size = v(5.9, 2.35, 2.39);
    let steel = surface("corrugated steel", &[part(m::HARD, 1.0, 0.04)])?;
    let floor = surface("plywood floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    Ok(space(
        boxed(size, &steel, floor, steel.clone())?,
        layout(size),
        3.5,
        "empty, doors closed",
        reported(
            Decay::T30,
            mid((0.8, 2.5)),
            "estimate: no published measurement",
        ),
        vec!["no row for steel: the hard row stands for the corrugated panels (4 cm)"],
    ))
}
