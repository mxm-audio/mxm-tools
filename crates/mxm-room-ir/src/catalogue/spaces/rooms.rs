use super::*;

pub fn living_room() -> Result<Space, Error> {
    // The drapes are the bay's curtains now, so no velour here.
    let walls = surface(
        "walls",
        &[
            part(m::PLASTERBOARD, 0.38, 0.0),
            part(m::PLASTERBOARD, 0.25, 0.2),
            part(m::WOOD_LINING, 0.17, 0.0),
            part(m::GLASS, 0.20, 0.0),
        ],
    )?;
    // The seating that was a fifth of this floor is now the sofa and armchairs below.
    let floor = surface(
        "floor",
        &[part(m::WOOD_FLOOR, 0.69, 0.0), part(m::CARPET, 0.31, 0.01)],
    )?;
    let ceiling = surface("ceiling", &[part(m::PLASTERBOARD, 1.0, 0.0)])?;
    let bay = [
        surface("bay floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
        surface("bay ceiling", &[part(m::PLASTERBOARD, 1.0, 0.0)])?,
        surface(
            "bay window",
            &[
                part(m::GLASS, 0.55, 0.0),
                part(m::PLASTER, 0.20, 0.0),
                part(m::CURTAIN, 0.25, 0.2),
            ],
        )?,
    ];
    // The plan, 6.2 by 4.5 m so that the room lies in its class's measured volumes: a chimney
    // breast 0.4 m proud of the y = 4.5 wall with an alcove either side, and a splayed bay window
    // off the x = 6.2 end, open to the room.
    let room = Room::extruded_regions(
        &[
            (
                vec![
                    (0.0, 0.0),
                    (6.2, 0.0),
                    (6.2, 1.25),
                    (6.2, 3.25),
                    (6.2, 4.5),
                    (3.9, 4.5),
                    (3.9, 4.1),
                    (2.5, 4.1),
                    (2.5, 4.5),
                    (0.0, 4.5),
                ],
                [floor, ceiling, walls],
            ),
            (vec![(6.2, 1.25), (6.8, 1.7), (6.8, 2.8), (6.2, 3.25)], bay),
        ],
        2.6,
    )?;
    // The seats row is measured per floor area and holds the whole seat, sides and back included,
    // so it lies on the top's share of each solid (about a quarter of its faces) and the rest is
    // the hard row: a wood-lining frame there counted the upholstery twice.
    let upholstery = surface(
        "sofa and armchairs",
        &[part(m::SEATS, 0.25, 0.45), part(m::HARD, 0.75, 0.0)],
    )?;
    let cabinet = surface("sideboard", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let books = surface("bookcase", &[part(m::WOOD_LINING, 1.0, 0.3)])?;
    let table = surface("coffee table", &[part(m::PARQUET, 1.0, 0.0)])?;
    let screen = surface(
        "television",
        &[part(m::GLASS, 0.5, 0.0), part(m::HARD, 0.5, 0.0)],
    )?;
    let solids = vec![
        // A three-seat sofa facing the television, its arms either side; the far listener sits on it.
        seat_facing_minus_x(
            (4.95, 5.65, 5.9),
            (0.12, 0.45, 0.85),
            (1.25, 3.25),
            &upholstery,
        ),
        block((4.95, 5.9), (1.05, 1.23), (0.12, 0.65), &upholstery),
        block((4.95, 5.9), (3.27, 3.45), (0.12, 0.65), &upholstery),
        // An armchair by the window wall facing +y, and one in the right-hand alcove facing −y,
        // each a cushion and a back.
        block((3.95, 4.8), (0.52, 1.15), (0.12, 0.45), &upholstery),
        block((3.95, 4.8), (0.3, 0.5), (0.12, 0.9), &upholstery),
        block((4.0, 4.75), (3.45, 4.06), (0.12, 0.45), &upholstery),
        block((4.0, 4.75), (4.08, 4.28), (0.12, 0.9), &upholstery),
        // The coffee table's top; its legs are left out.
        block((3.75, 4.55), (1.85, 2.85), (0.38, 0.42), &table),
        // A low sideboard under a wall-hung television at the x = 0 end.
        block((0.1, 0.55), (1.3, 2.8), (0.1, 0.55), &cabinet),
        block((0.15, 0.22), (1.55, 2.55), (0.75, 1.35), &screen),
        // Books in the left-hand alcove.
        block((0.4, 2.3), (4.15, 4.45), (0.03, 2.15), &books),
    ];
    Ok(Space {
        room: room.with_solids(&solids)?,
        air: Air::standard(),
        sources: sources(v(1.0, 2.05, 1.2), v(1.0, 1.15, 1.2), v(1.0, 2.95, 1.2)),
        positions: positions(v(2.8, 1.85, 1.2), v(5.3, 2.5, 1.2)),
        non_diffuse: false,
        seam_hz: None,
        max_time_s: 2.0,
        occupancy: "unoccupied, furnished",
        reference: gated(
            Decay::T30,
            octaves([
                (0.52, 0.62),
                (0.62, 0.67),
                (0.70, 0.74),
                (0.67, 0.84),
                (0.63, 0.83),
                (0.67, 0.80),
            ]),
            "Hoshi Table 7: three furnished living-dining rooms, 74–175 m³",
        ),
        notes: vec![
            "panel walls and ceiling on studs, as in the measured rooms, absorb at 125–250 Hz",
            "a chimney breast with an alcove either side, and a splayed bay window with curtains (the curtain row) open to the room",
            "the furniture as solids: a three-seat sofa with arms, two armchairs, a coffee table top, a sideboard under a wall-hung television, a bookcase in an alcove; the upholstery is the seats row over a quarter of its faces (its top area) and the hard row over the rest, so the seat is counted once; the floor wood with a rug",
            "the coffee table's solid top is the parquet row, the television half glass, half hard; books are wood lining 0.3 m rough",
            "the far listener sits on the sofa",
        ],
    })
}

pub fn tiled_bathroom() -> Result<Space, Error> {
    // The towels are the rail's solid now, so no velour here.
    let walls = surface(
        "walls",
        &[
            part(m::TILE, 0.87, 0.0),
            part(m::WOOD_LINING, 0.08, 0.0),
            part(m::GLASS, 0.05, 0.0),
        ],
    )?;
    // The hard row that stood for the bath is the bath below; a cotton mat beside it.
    let floor = surface(
        "floor",
        &[part(m::TILE, 0.92, 0.0), part(m::CARPET_THIN, 0.08, 0.01)],
    )?;
    let ceiling = surface("ceiling", &[part(m::PLASTER, 1.0, 0.0)])?;
    let bath = surface("bath", &[part(m::HARD, 1.0, 0.1)])?;
    let vanity = surface(
        "vanity unit and basin",
        &[part(m::WOOD_LINING, 0.6, 0.0), part(m::HARD, 0.4, 0.0)],
    )?;
    let ceramic = surface("WC", &[part(m::HARD, 1.0, 0.0)])?;
    let towels = surface("towels", &[part(m::VELOUR, 1.0, 0.05)])?;
    let solids = [
        // A 1.7 m bath across the far end, its rim at 0.55 m; its well is left out.
        block((1.78, 2.47), (0.03, 1.73), (0.03, 0.55), &bath),
        // A vanity unit with its basin, and the WC's pan and cistern, on the y = 0 wall.
        block((0.85, 1.45), (0.03, 0.48), (0.08, 0.85), &vanity),
        block((0.22, 0.58), (0.2, 0.7), (0.03, 0.42), &ceramic),
        block((0.2, 0.6), (0.03, 0.18), (0.45, 0.85), &ceramic),
        // Towels over a heated rail on the y = 2 wall.
        block((0.9, 1.5), (1.88, 1.96), (0.9, 1.6), &towels),
    ];
    Ok(Space {
        room: boxed(v(2.5, 2.0, 2.5), &walls, floor, ceiling)?.with_solids(&solids)?,
        air: Air::standard(),
        sources: sources(v(0.8, 1.0, 1.5), v(0.8, 0.6, 1.5), v(0.8, 1.4, 1.5)),
        positions: positions(v(1.5, 0.8, 1.4), v(2.1, 1.5, 1.6)),
        non_diffuse: false,
        seam_hz: None,
        max_time_s: 2.5,
        occupancy: "unoccupied, towels and a door",
        reference: reported(
            Decay::T30,
            mid((0.6, 1.2)),
            "estimate (research notes §2): no published measurement",
        ),
        notes: vec![
            "a bath across the far end (the hard row, its well 0.1 m rough), a vanity unit with its basin (wood lining and the hard row), a WC's pan and cistern and towels on a rail (velour) as solids",
            "walls tiled, the door the wood lining row; a cotton mat the thin carpet row; the far listener stands over the bath",
        ],
    })
}

pub fn hard_small_room() -> Result<Space, Error> {
    let size = v(9.0, 7.0, 3.0);
    // The cupboards are solids now, so the wood lining left is the pinboards and the door.
    let walls = surface(
        "walls",
        &[
            part(m::PLASTERBOARD, 0.50, 0.2),
            part(m::GLASS, 0.30, 0.0),
            part(m::WOOD_LINING, 0.15, 0.1),
            part(m::VELOUR, 0.05, 0.1),
        ],
    )?;
    // The desks and chairs that were the pews row over half the floor are the solids below; the
    // floor is lino on the slab.
    let floor = surface("floor", &[part(m::HARD, 1.0, 0.0)])?;
    let ceiling = surface(
        "ceiling",
        &[
            part(m::PLASTERBOARD, 0.25, 0.0),
            part(m::GLASS_WOOL, 0.75, 0.0),
        ],
    )?;
    let desk = surface("desk tops", &[part(m::PARQUET, 1.0, 0.0)])?;
    let cupboard = surface(
        "cupboards and teacher's desk",
        &[part(m::WOOD_LINING, 1.0, 0.0)],
    )?;
    let hard = surface("frames", &[part(m::HARD, 1.0, 0.0)])?;
    // Twelve double desks in four rows facing the board at x = 0, a chair behind each place.
    let mut solids = Vec::new();
    let mut chairs = Vec::new();
    for row in 0..4 {
        let x = 2.8 + 1.4 * row as f64;
        for y in [0.9, 2.9, 4.9] {
            solids.push(block((x, x + 0.6), (y, y + 1.2), (0.71, 0.75), &desk));
            for c in [0.1, 0.65] {
                chairs.push(seat_facing_minus_x(
                    (x + 0.65, x + 1.05, x + 1.1),
                    (0.4, 0.46, 0.85),
                    (y + c, y + c + 0.45),
                    &hard,
                ));
            }
        }
    }
    solids.extend(seating("chairs", m::WOODEN_CHAIRS, 0.1, chairs)?);
    solids.extend([
        // The teacher's desk at the front, a wall of full-height cupboards along the back, and low
        // cupboards under the windows.
        block((0.5, 1.2), (5.2, 6.6), (0.05, 0.75), &cupboard),
        block((8.45, 8.95), (0.6, 6.4), (0.05, 2.2), &cupboard),
        block((2.0, 8.3), (0.05, 0.5), (0.05, 0.85), &cupboard),
    ]);
    Ok(space(
        boxed(size, &walls, floor, ceiling)?.with_solids(&solids)?,
        (
            sources(v(1.5, 3.3, 1.6), v(1.5, 2.3, 1.6), v(1.5, 4.3, 1.6)),
            positions(v(3.8, 3.0, 1.2), v(7.6, 4.4, 1.2)),
        ),
        2.0,
        "unoccupied, desks and chairs",
        gated(
            Decay::T20,
            Target::Max {
                first: 1,
                last: 4,
                range: (0.34, 0.82),
            },
            "Keränen Table 3: 62 enclosed classrooms, maximum T20 over 250 Hz–2 kHz",
        ),
        vec![
            "twelve double desks in four rows and 24 chairs as solids: desk tops the parquet row, the chairs the wooden chairs row over their area seen from above and the hard row over the rest; the floor lino (the hard row)",
            "a teacher's desk, a wall of full-height cupboards along the back and low cupboards under the windows, wood lining",
            "absorbent tiles over 75 % of the ceiling, as the measured classrooms have; plasterboard partitions, curtains at the windows, pinboards and the door wood lining",
            "the near listener sits in the front row",
        ],
    ))
}

pub fn kitchen() -> Result<Space, Error> {
    let size = v(4.2, 3.4, 2.5);
    // The wall cupboards are solids now: the wood lining left is the door.
    let walls = surface(
        "walls",
        &[
            part(m::PLASTER, 0.55, 0.0),
            part(m::TILE, 0.15, 0.0),
            part(m::WOOD_LINING, 0.05, 0.0),
            part(m::GLASS, 0.10, 0.0),
            part(m::CURTAIN, 0.15, 0.2),
        ],
    )?;
    // A rug under the table.
    let floor = surface(
        "floor",
        &[part(m::TILE, 0.8, 0.0), part(m::CARPET, 0.2, 0.01)],
    )?;
    let ceiling = surface("ceiling", &[part(m::PLASTERBOARD, 1.0, 0.0)])?;
    let units = surface(
        "units and worktop",
        &[part(m::WOOD_LINING, 0.8, 0.0), part(m::HARD, 0.2, 0.0)],
    )?;
    let tall = surface(
        "fridge and oven housing",
        &[part(m::WOOD_LINING, 0.5, 0.0), part(m::HARD, 0.5, 0.0)],
    )?;
    let table = surface("table top", &[part(m::PARQUET, 1.0, 0.0)])?;
    let hard = surface("frames", &[part(m::HARD, 1.0, 0.0)])?;
    let mut solids = vec![
        // Base units with the sink and hob along the y = 0 wall, wall cupboards above them, and a
        // tall fridge and oven housing at their end.
        block((0.03, 3.0), (0.03, 0.63), (0.03, 0.92), &units),
        block((0.03, 2.4), (0.03, 0.38), (1.45, 2.15), &units),
        block((3.05, 3.65), (0.03, 0.66), (0.03, 2.1), &tall),
        // A table, its legs left out.
        block((1.5, 2.7), (2.0, 2.8), (0.72, 0.76), &table),
    ];
    // A cushioned bench along the y = 3.4 wall, seat and back.
    solids.extend(seating(
        "cushioned bench",
        m::SEATS,
        0.05,
        vec![
            block((1.5, 2.7), (2.88, 3.3), (0.03, 0.47), &hard),
            block((1.5, 2.7), (3.32, 3.37), (0.5, 0.95), &hard),
        ],
    )?);
    // A wooden chair at either end of the table.
    solids.extend(seating(
        "wooden chairs",
        m::WOODEN_CHAIRS,
        0.0,
        vec![
            seat_facing_plus_x((1.42, 1.02, 0.97), (0.42, 0.46, 0.9), (2.2, 2.6), &hard),
            seat_facing_minus_x((2.78, 3.18, 3.23), (0.42, 0.46, 0.9), (2.2, 2.6), &hard),
        ],
    )?);
    Ok(space(
        boxed(size, &walls, floor, ceiling)?.with_solids(&solids)?,
        layout(size),
        2.0,
        "unoccupied, a table, chairs and a bench",
        reported(
            Decay::T30,
            Target::Octaves([None, None, None, Some((0.68, 0.68)), None, None]),
            "Jackson & Leventhall via Hoshi p. 1 (secondary): 50 kitchens, 0.68 s at 1 kHz",
        ),
        vec![
            "base units along one wall with wall cupboards above and a tall fridge and oven housing, as solids: wood lining with the hard row for worktop and appliances",
            "a table top (the parquet row), a cushioned bench (the seats row over its area seen from above, the hard row over the rest) and two wooden chairs (the wooden chairs row likewise)",
            "a tiled splashback the tile row, blinds curtain; a tiled floor with a rug under the table",
        ],
    ))
}

pub fn bedroom() -> Result<Space, Error> {
    let size = v(4.4, 3.8, 2.6);
    // The wardrobe and chest are solids, so the wood lining left is the door and skirting.
    let walls = surface(
        "walls",
        &[
            part(m::PLASTERBOARD, 0.63, 0.0),
            part(m::GLASS, 0.15, 0.0),
            part(m::CURTAIN, 0.15, 0.2),
            part(m::WOOD_LINING, 0.07, 0.0),
        ],
    )?;
    let floor = surface(
        "floor",
        &[
            part(m::CARPET, 0.867, 0.01),
            part(m::WOOD_FLOOR, 0.133, 0.0),
        ],
    )?;
    let ceiling = surface("ceiling", &[part(m::PLASTERBOARD, 1.0, 0.0)])?;
    let wood = surface(
        "headboard, bedside tables, wardrobe and chest",
        &[part(m::WOOD_LINING, 1.0, 0.0)],
    )?;
    let hard = surface("frames", &[part(m::HARD, 1.0, 0.0)])?;
    // A double bed, its headboard against the y = 0 wall: the seats row over its top, as bedding.
    let mut solids = seating(
        "bed",
        m::SEATS,
        0.1,
        vec![block((2.35, 3.75), (0.15, 2.15), (0.05, 0.55), &hard)],
    )?;
    solids.extend([
        block((2.3, 3.8), (0.03, 0.1), (0.05, 1.1), &wood),
        block((1.75, 2.22), (0.05, 0.5), (0.05, 0.6), &wood),
        block((3.88, 4.35), (0.05, 0.5), (0.05, 0.6), &wood),
        // A double wardrobe on the y = 3.8 wall and a chest of drawers under the window.
        block((1.2, 2.6), (3.17, 3.77), (0.03, 2.1), &wood),
        block((3.9, 4.37), (2.6, 3.6), (0.05, 0.85), &wood),
    ]);
    Ok(space(
        boxed(size, &walls, floor, ceiling)?.with_solids(&solids)?,
        layout(size),
        1.5,
        "unoccupied, a made bed",
        reported(
            Decay::T30,
            octaves([
                (0.34, 0.38),
                (0.35, 0.44),
                (0.40, 0.51),
                (0.38, 0.48),
                (0.36, 0.46),
                (0.37, 0.44),
            ]),
            "Hoshi Table 7: three furnished bedrooms of 42–66 m³",
        ),
        vec![
            "a made double bed as a solid, the seats row over its top (its area seen from above) for the bedding and the hard row over the rest, with a headboard and two bedside tables",
            "a double wardrobe and a chest of drawers under the window as solids, wood lining; the walls plasterboard with glass, curtains and the door",
            "the floor carpet with a margin of boards; the far listener stands at the foot of the bed",
        ],
    ))
}

pub fn narrow_hallway() -> Result<Space, Error> {
    // The coats are the alcove's solid now, so no velour here.
    let walls = surface(
        "walls",
        &[
            part(m::PLASTER, 0.75, 0.0),
            part(m::WOOD_LINING, 0.20, 0.0),
            part(m::GLASS, 0.05, 0.0),
        ],
    )?;
    let floor = surface(
        "floor",
        &[
            part(m::WOOD_FLOOR, 0.85, 0.0),
            part(m::CARPET_THIN, 0.15, 0.01),
        ],
    )?;
    let ceiling = surface("ceiling", &[part(m::PLASTERBOARD, 1.0, 0.0)])?;
    let alcove = [
        surface("alcove floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
        surface("alcove ceiling", &[part(m::PLASTERBOARD, 1.0, 0.0)])?,
        surface("alcove walls", &[part(m::PLASTER, 1.0, 0.0)])?,
    ];
    // The plan: a hall 6 m by 1.3 m, with a coat alcove 0.45 m deep off it by the front door.
    let room = Room::extruded_regions(
        &[
            (
                vec![
                    (0.0, 0.0),
                    (0.3, 0.0),
                    (1.5, 0.0),
                    (6.0, 0.0),
                    (6.0, 1.3),
                    (0.0, 1.3),
                ],
                [floor, ceiling, walls],
            ),
            (
                vec![(0.3, -0.45), (1.5, -0.45), (1.5, 0.0), (0.3, 0.0)],
                alcove,
            ),
        ],
        2.5,
    )?;
    let coats = surface("coats", &[part(m::VELOUR, 1.0, 0.3)])?;
    // Coats on hooks in the alcove.
    let solids = [block((0.4, 1.4), (-0.4, -0.1), (0.9, 1.85), &coats)];
    Ok(space(
        room.with_solids(&solids)?,
        layout(v(6.0, 1.3, 2.5)),
        2.5,
        "empty, doors closed",
        reported(
            Decay::T30,
            mid((0.6, 1.0)),
            "estimate: no published measurement",
        ),
        vec![
            "plaster walls 1.3 m apart, the class's flutter; doors are the wood lining row, a runner the thin carpet",
            "a coat alcove 0.45 m deep by the front door, the coats on its hooks a velour solid (0.3 m rough); otherwise empty",
        ],
    ))
}

pub fn walk_in_closet() -> Result<Space, Error> {
    // Hanging clothes and shelving are the solids below: the walls behind them are plasterboard
    // and the door wood lining.
    let walls = surface(
        "walls",
        &[
            part(m::PLASTERBOARD, 0.85, 0.0),
            part(m::WOOD_LINING, 0.15, 0.0),
        ],
    )?;
    let floor = surface("floor", &[part(m::CARPET, 1.0, 0.01)])?;
    let ceiling = surface("ceiling", &[part(m::PLASTERBOARD, 1.0, 0.0)])?;
    let clothes = surface("hanging clothes", &[part(m::VELOUR, 1.0, 0.5)])?;
    let shelves = surface(
        "shelves of shoes and boxes",
        &[part(m::WOOD_LINING, 0.6, 0.3), part(m::HARD, 0.4, 0.3)],
    )?;
    let solids = [
        // Along the y = 0 wall: long clothes on a rail, boxes on a shelf above it.
        block((0.3, 1.97), (0.03, 0.55), (0.35, 1.95), &clothes),
        block((0.3, 1.97), (0.03, 0.5), (2.02, 2.37), &shelves),
        // Along the y = 1.6 wall: shelving full height.
        block((0.3, 1.97), (1.27, 1.57), (0.03, 2.37), &shelves),
    ];
    Ok(space(
        boxed(v(2.0, 1.6, 2.4), &walls, floor, ceiling)?.with_solids(&solids)?,
        (
            sources(v(0.35, 0.91, 1.45), v(0.35, 0.72, 1.45), v(0.35, 1.1, 1.45)),
            positions(v(0.9, 0.89, 1.3), v(1.65, 0.93, 1.4)),
        ),
        0.8,
        "full of hanging clothes",
        reported(
            Decay::T20,
            mid((0.08, 0.2)),
            "estimate (survey row 4): a tiny enclosure under 0.2 s",
        ),
        vec![
            "2 m by 1.6 m: clothes on a rail along one side (velour, 0.5 m rough) with boxes on a shelf above, and full-height shelving of shoes and boxes opposite (wood lining and the hard row, 0.3 m rough), as solids",
            "the sources and listeners stand in the 0.7 m aisle between them, the door at the near end",
        ],
    ))
}

pub fn shower_stall() -> Result<Space, Error> {
    // Tiled walls, and the glass screens and door as the glazed tile row: small stiff panes, as in
    // the car cabin. A towel over the screen is thinner than a solid, so it stays velour here.
    let walls = surface(
        "tiles and glass screens",
        &[part(m::TILE, 0.91, 0.0), part(m::VELOUR, 0.09, 0.05)],
    )?;
    let floor = surface("floor", &[part(m::TILE, 1.0, 0.0)])?;
    let ceiling = surface("ceiling", &[part(m::PLASTER, 1.0, 0.0)])?;
    // A neo-angle stall: two tiled walls, a fixed screen on the x = 1.2 side and the door on the
    // splayed corner.
    let plan = [(0.0, 0.0), (1.2, 0.0), (1.2, 0.7), (0.9, 1.0), (0.0, 1.0)];
    Ok(space(
        Room::extruded(&plan, 2.3, [floor, ceiling, walls])?,
        (
            sources(v(0.3, 0.5, 1.7), v(0.3, 0.25, 1.7), v(0.3, 0.75, 1.7)),
            positions(v(0.62, 0.4, 1.55), v(0.9, 0.62, 1.3)),
        ),
        2.0,
        "empty, a towel over the screen",
        reported(
            Decay::T30,
            mid((0.4, 1.0)),
            "estimate: below the tiled bathroom's 0.6–1.2 s (survey row 2)",
        ),
        vec![
            "a neo-angle plan: two tiled walls, a fixed glass screen and the door across the splayed corner, so no two walls face each other across the door",
            "the toughened glass screens are the glazed tile row, small stiff panes as in the car cabin; a towel over the screen the velour row, thinner than a solid",
        ],
    ))
}

pub fn attic_room() -> Result<Space, Error> {
    // The sofa that was a fifth of this floor is the solid below; a rug on the boards.
    let floor = surface(
        "floor",
        &[part(m::WOOD_FLOOR, 0.5, 0.0), part(m::CARPET, 0.5, 0.01)],
    )?;
    let ceiling = surface(
        "roof slope",
        &[
            part(m::WOOD_LINING, 0.7, 0.15),
            part(m::GLASS, 0.1, 0.0),
            part(m::PLASTERBOARD, 0.2, 0.0),
        ],
    )?;
    let walls = surface(
        "walls",
        &[
            part(m::PLASTERBOARD, 0.8, 0.0),
            part(m::WOOD_LINING, 0.1, 0.0),
            part(m::CURTAIN, 0.1, 0.2),
        ],
    )?;
    let plan = [(0.0, 0.0), (6.5, 0.0), (6.5, 5.0), (0.0, 5.0)];
    let chimney = surface("chimney breast", &[part(m::PLASTER, 1.0, 0.0)])?;
    let table = surface("desk and coffee table tops", &[part(m::PARQUET, 1.0, 0.0)])?;
    let books = surface("bookcase", &[part(m::WOOD_LINING, 1.0, 0.3)])?;
    let hard = surface("frames", &[part(m::HARD, 1.0, 0.0)])?;
    let mut solids = vec![
        // A plastered chimney breast against the high wall, rising to just under the slope.
        block((2.8, 3.6), (4.4, 4.97), (0.03, 2.85), &chimney),
        // A low bookcase along the knee wall, a coffee table, and a desk at the gable window.
        block((1.6, 4.8), (0.03, 0.33), (0.03, 0.95), &books),
        block((4.1, 4.8), (3.0, 4.0), (0.38, 0.42), &table),
        block((0.05, 0.75), (0.5, 1.7), (0.71, 0.75), &table),
    ];
    // A three-seat sofa facing the sources at the high end, its arms either side; the far listener
    // sits on it.
    solids.extend(seating(
        "sofa",
        m::SEATS,
        0.45,
        vec![
            seat_facing_minus_x((5.2, 5.9, 6.15), (0.12, 0.45, 0.85), (2.6, 4.4), &hard),
            block((5.2, 6.15), (2.4, 2.58), (0.12, 0.65), &hard),
            block((5.2, 6.15), (4.42, 4.6), (0.12, 0.65), &hard),
        ],
    )?);
    solids.extend(seating(
        "desk chair",
        m::MEDIUM_SEATS,
        0.1,
        vec![seat_facing_minus_x(
            (0.85, 1.25, 1.3),
            (0.42, 0.48, 0.95),
            (0.9, 1.35),
            &hard,
        )],
    )?);
    Ok(space(
        under_sloping_ceiling(&plan, (1.3, 0.0, 0.36), [floor, ceiling, walls])?
            .with_solids(&solids)?,
        (
            sources(v(1.2, 3.2, 1.3), v(1.2, 2.2, 1.3), v(1.2, 4.2, 1.3)),
            positions(v(3.0, 3.0, 1.2), v(5.5, 3.6, 1.2)),
        ),
        2.0,
        "unoccupied, a sofa, a desk and a rug",
        reported(
            Decay::T30,
            mid((0.4, 0.7)),
            "estimate: no published measurement",
        ),
        vec![
            "a lean-to roof from 1.3 m to 3.1 m, boarded between rafters (0.15 m), with a skylight",
            "a plastered chimney breast against the high wall, as a solid",
            "a sofa with arms (the seats row over its area seen from above, the hard row over the rest), a coffee table, a desk and chair at the gable window and a low bookcase along the knee wall, as solids; the floor boards, half under a large rug",
            "the far listener sits on the sofa",
        ],
    ))
}

pub fn brick_cellar() -> Result<Space, Error> {
    const WIDTH: f64 = 4.5;
    const SPRING: f64 = 1.4;
    let floor = surface(
        "flagstones",
        &[part(m::SANDSTONE, 0.6, 0.0), part(m::HARD, 0.4, 0.0)],
    )?;
    // The racks are solids now; the wood lining left is the door.
    let walls = surface(
        "walls",
        &[part(m::BRICK, 0.95, 0.0), part(m::WOOD_LINING, 0.05, 0.0)],
    )?;
    let vault = surface("barrel vault", &[part(m::BRICK, 1.0, 0.0)])?;
    // Cross-section in (y, z): the floor, a wall to the springing, a vault of six facets, the wall.
    let radius = WIDTH / 2.0;
    let mut section = vec![((0.0, 0.0), 0), ((WIDTH, 0.0), 1), ((WIDTH, SPRING), 2)];
    for i in 1..6 {
        let theta = PI * i as f64 / 6.0;
        section.push((
            (radius + radius * theta.cos(), SPRING + radius * theta.sin()),
            2,
        ));
    }
    section.push(((0.0, SPRING), 1));
    let racks = surface(
        "wine racks",
        &[part(m::WOOD_LINING, 0.5, 0.3), part(m::HARD, 0.5, 0.3)],
    )?;
    let barrel = surface("barrels", &[part(m::PARQUET, 1.0, 0.0)])?;
    // Two wine racks against the side walls below the springing, and three barrels on their sides
    // along the y = 0 wall at the far end.
    let mut solids = vec![
        block((1.0, 4.0), (0.05, 0.45), (0.05, 1.45), &racks),
        block((5.0, 8.5), (4.05, 4.45), (0.05, 1.45), &racks),
    ];
    for x in [6.0, 6.8, 7.6] {
        solids.push(cylinder_along_y((x, 0.37), 0.32, 10, (0.1, 1.0), &barrel));
    }
    Ok(space(
        swept(Axis::X, &section, 9.0, 1, vec![floor, walls, vault])?.with_solids(&solids)?,
        (
            sources(v(1.5, 2.25, 1.5), v(1.5, 1.25, 1.5), v(1.5, 3.25, 1.5)),
            positions(v(4.0, 2.0, 1.5), v(7.5, 2.6, 1.5)),
        ),
        3.0,
        "empty, two wine racks and three barrels",
        reported(
            Decay::T30,
            mid((0.8, 1.5)),
            "estimate: no published measurement",
        ),
        vec![
            "a barrel vault of six facets on 1.4 m walls",
            "two wine racks against the side walls (a timber lattice, wood lining, holding bottles, the hard row; 0.3 m rough) and three barrels on their sides (ten-sided; solid oak as the parquet row), as solids; the door wood lining",
        ],
    ))
}

pub fn garage() -> Result<Space, Error> {
    let size = v(6.0, 5.5, 2.6);
    // No row for a steel door: the hard row stands for the up-and-over door across the x = 0 wall.
    let door = surface(
        "door wall",
        &[part(m::HARD, 0.65, 0.05), part(m::BLOCK_PAINTED, 0.35, 0.0)],
    )?;
    // The shelves are a solid now; a side door and a small window remain in the walls.
    let walls = surface(
        "walls",
        &[
            part(m::BLOCK_PAINTED, 0.92, 0.0),
            part(m::WOOD_LINING, 0.05, 0.0),
            part(m::GLASS, 0.03, 0.0),
        ],
    )?;
    let floor = surface("floor", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?;
    let ceiling = surface(
        "ceiling",
        &[part(m::PLASTERBOARD, 0.5, 0.0), part(m::HARD, 0.5, 0.2)],
    )?;
    let car = surface("car", &[part(m::HARD, 0.82, 0.0), part(m::TILE, 0.18, 0.0)])?;
    let shelves = surface(
        "steel shelving with boxes and tins",
        &[part(m::HARD, 0.85, 0.4), part(m::WOOD_LINING, 0.15, 0.4)],
    )?;
    let solids = [
        // A hatchback parked nose in, in the y < 2.5 bay: its side profile swept across its width,
        // the wheels left out.
        Prism {
            section: vec![
                (1.2, 0.22),
                (5.6, 0.22),
                (5.6, 0.68),
                (5.4, 0.85),
                (4.3, 0.98),
                (3.6, 1.42),
                (2.2, 1.42),
                (1.6, 1.0),
                (1.2, 0.9),
            ],
            y: (0.6, 2.4),
            material: car,
        },
        // Steel shelving along the y = 5.5 wall.
        block((1.5, 4.8), (5.05, 5.47), (0.03, 2.0), &shelves),
    ];
    Ok(space(
        Room::shoebox(
            size,
            [door, walls.clone(), walls.clone(), walls, floor, ceiling],
        )?
        .with_solids(&solids)?,
        (
            sources(v(1.0, 3.9, 1.5), v(1.0, 3.3, 1.5), v(1.0, 4.5, 1.5)),
            positions(v(2.8, 3.7, 1.4), v(4.6, 4.2, 1.55)),
        ),
        3.5,
        "a car in one bay, shelves along one wall",
        reported(
            Decay::T30,
            mid((1.5, 2.5)),
            "estimate: no published measurement",
        ),
        vec![
            "no row for a steel door: the hard row stands for the up-and-over door across the front wall; painted block walls with a side door and a small window",
            "a car parked in one bay as a solid, its side profile swept across its width: body the hard row, windows the glazed tile row (small stiff panes, as in the car cabin), wheels left out",
            "steel shelving with tins and boxes along one wall (the hard row with some wood lining, 0.4 m rough) as a solid; the sources and listeners stand in the free bay",
        ],
    ))
}

pub fn empty_flat() -> Result<Space, Error> {
    let size = v(5.6, 4.3, 2.6);
    // The balcony door's glass is its recess's now; a window stays in the walls.
    let walls = surface(
        "walls",
        &[
            part(m::PLASTERBOARD, 0.50, 0.0),
            part(m::PLASTER, 0.35, 0.0),
            part(m::GLASS, 0.15, 0.0),
        ],
    )?;
    let floor = surface("floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let ceiling = surface("ceiling", &[part(m::PLASTERBOARD, 1.0, 0.0)])?;
    let recess = [
        surface("threshold", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
        surface("door head", &[part(m::PLASTER, 1.0, 0.0)])?,
        surface(
            "balcony door and reveals",
            &[part(m::GLASS, 0.75, 0.0), part(m::PLASTER, 0.25, 0.0)],
        )?,
    ];
    // The plan: a concrete column 0.4 m by 0.35 m proud of the party wall at y = 4.3, and a balcony
    // door set 0.3 m back in the external wall at x = 5.6, its head at 2.2 m.
    let room = Room::stepped_regions(&[
        Region {
            plan: vec![
                (0.0, 0.0),
                (5.6, 0.0),
                (5.6, 1.2),
                (5.6, 3.0),
                (5.6, 4.3),
                (3.0, 4.3),
                (3.0, 3.95),
                (2.6, 3.95),
                (2.6, 4.3),
                (0.0, 4.3),
            ],
            materials: [floor, ceiling, walls],
            height: size.z,
        },
        Region {
            plan: vec![(5.6, 1.2), (5.9, 1.2), (5.9, 3.0), (5.6, 3.0)],
            materials: recess,
            height: 2.2,
        },
    ])?;
    let concrete = surface("downstand beam", &[part(m::PLASTER, 1.0, 0.0)])?;
    // A downstand beam across the ceiling from the column to the far wall.
    let solids = [block((2.6, 3.0), (0.03, 3.92), (2.27, 2.57), &concrete)];
    Ok(space(
        room.with_solids(&solids)?,
        layout(size),
        3.0,
        "unfurnished",
        reported(
            Decay::T30,
            mid((1.2, 1.8)),
            "estimate: longer than the furnished rooms' live outlier (research notes §1, 1.1–1.35 s at 500 Hz–1 kHz)",
        ),
        vec![
            "the living room's size, emptied: stud walls, a plaster party wall, bare boards",
            "its architecture kept: a concrete column proud of the party wall with a downstand beam across the ceiling from it (a solid), and a glazed balcony door set back in the external wall's reveal, its head at 2.2 m",
        ],
    ))
}

pub fn sauna() -> Result<Space, Error> {
    let size = v(2.3, 2.0, 2.2);
    // The benches are the solids below, so the lining is all tongue-and-groove.
    let walls = surface("walls", &[part(m::WOOD_LINING, 1.0, 0.05)])?;
    let floor = surface(
        "floor",
        &[part(m::WOOD_FLOOR, 0.6, 0.0), part(m::TILE, 0.4, 0.0)],
    )?;
    let ceiling = surface("ceiling", &[part(m::WOOD_LINING, 1.0, 0.05)])?;
    let bench = surface("benches", &[part(m::WOOD_LINING, 1.0, 0.05)])?;
    let heater = surface(
        "heater and stones",
        &[part(m::HARD, 0.85, 0.0), part(m::BALLAST, 0.15, 0.1)],
    )?;
    let solids = [
        // Two tiers of slatted benches on open frames along the x = 2.3 wall, the lower at 0.5 m
        // and the upper at 1.0 m; the frames are left out.
        block((1.25, 1.62), (0.03, 1.97), (0.42, 0.5), &bench),
        block((1.67, 2.27), (0.03, 1.97), (0.92, 1.0), &bench),
        // The heater in the corner by the door, stones on top.
        block((0.05, 0.5), (1.45, 1.95), (0.05, 0.85), &heater),
    ];
    let (sources, [near, _]) = layout(size);
    Ok(space(
        boxed(size, &walls, floor, ceiling)?.with_solids(&solids)?,
        (sources, positions(near.receiver, v(1.95, 1.16, 1.75))),
        1.0,
        "empty",
        reported(
            Decay::T20,
            mid((0.3, 0.6)),
            "estimate: no published measurement",
        ),
        vec![
            "tongue-and-groove lining throughout; two tiers of slatted benches along the far wall as solids, wood lining, their open frames left out",
            "the heater a solid, steel as the hard row with its stones the crushed-stone ballast row on top",
            "the far listener sits on the upper bench",
        ],
    ))
}

pub fn meeting_room() -> Result<Space, Error> {
    let size = v(7.0, 4.5, 2.8);
    let walls = surface(
        "walls",
        &[
            part(m::PLASTERBOARD, 0.42, 0.0),
            part(m::GLASS, 0.30, 0.0),
            part(m::WOOD_LINING, 0.10, 0.1),
            part(m::CURTAIN, 0.18, 0.2),
        ],
    )?;
    // Carpet tiles cemented to the slab, as in most offices.
    let floor = surface("floor", &[part(m::CARPET_THIN, 1.0, 0.01)])?;
    let ceiling = surface("ceiling", &[part(m::PLASTERBOARD, 1.0, 0.0)])?;
    // The plan: a structural column 0.4 m by 0.35 m in the window wall at y = 0.
    let plan = [
        (0.0, 0.0),
        (3.3, 0.0),
        (3.3, 0.35),
        (3.7, 0.35),
        (3.7, 0.0),
        (7.0, 0.0),
        (7.0, 4.5),
        (0.0, 4.5),
    ];
    let table = surface("meeting table top", &[part(m::PARQUET, 1.0, 0.0)])?;
    let credenza = surface("credenza", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let screen = surface(
        "display",
        &[part(m::GLASS, 0.5, 0.0), part(m::HARD, 0.5, 0.0)],
    )?;
    let hard = surface("frames", &[part(m::HARD, 1.0, 0.0)])?;
    let mut solids = vec![
        // A 3 m by 1.1 m table top, its pedestals left out; a credenza at the far end and a display
        // on the wall at the near end.
        block((2.0, 5.0), (1.7, 2.8), (0.72, 0.76), &table),
        block((6.5, 6.95), (1.2, 3.3), (0.05, 0.75), &credenza),
        block((0.05, 0.12), (1.5, 3.0), (0.9, 1.75), &screen),
    ];
    // Five office chairs along each side, facing the table: a seat and a back each.
    let mut chairs = Vec::new();
    for k in 0..5 {
        let x = 2.3 + 0.6 * k as f64;
        let across = (x - 0.24, x + 0.24);
        chairs.extend(chair_along_y(
            across,
            (1.12, 1.6),
            (1.02, 1.08),
            (0.42, 0.5, 1.0),
            &hard,
        ));
        chairs.extend(chair_along_y(
            across,
            (2.9, 3.38),
            (3.42, 3.48),
            (0.42, 0.5, 1.0),
            &hard,
        ));
    }
    solids.extend(seating("office chairs", m::MEDIUM_SEATS, 0.1, chairs)?);
    Ok(space(
        Room::extruded(&plan, size.z, [floor, ceiling, walls])?.with_solids(&solids)?,
        layout(size),
        1.8,
        "unoccupied, a table and chairs",
        reported(
            Decay::T20,
            Target::Mean {
                first: 0,
                last: 5,
                range: (0.54, 0.61),
            },
            "SoundCam Table 7: one untreated conference room, broadband 0.54–0.61 s over ten microphones",
        ),
        vec![
            "untreated: a glass wall, stud partitions, blinds, carpet tiles on the slab (the thin carpet row); a structural column in the window wall",
            "a table top (the parquet row), ten office chairs as a seat and a back each (the medium seats row over their area seen from above, the hard row over the rest), a credenza and a wall display, as solids",
        ],
    ))
}

pub fn open_plan_office() -> Result<Space, Error> {
    let size = v(24.0, 16.0, 2.9);
    // The columns are solids now, so the walls keep only their sills, convector casings and
    // reveals by depth.
    let walls = surface(
        "walls",
        &[
            part(m::PLASTERBOARD, 0.5, 0.5),
            part(m::GLASS, 0.25, 0.2),
            part(m::CURTAIN, 0.15, 0.2),
            part(m::WOOD_LINING, 0.1, 0.3),
        ],
    )?;
    let floor = surface("floor", &[part(m::CARPET, 1.0, 0.01)])?;
    let ceiling = surface(
        "ceiling",
        &[
            part(m::MINERAL_BOARD, 0.95, 0.0),
            part(m::PLASTERBOARD, 0.05, 0.0),
        ],
    )?;
    // The plan: the floor of an office building, its stair and lift core 6 m by 3.5 m built into
    // the middle of the y = 16 side.
    let plan = [
        (0.0, 0.0),
        (24.0, 0.0),
        (24.0, 16.0),
        (15.0, 16.0),
        (15.0, 12.5),
        (9.0, 12.5),
        (9.0, 16.0),
        (0.0, 16.0),
    ];
    // Monitors, keyboards and clutter on the desk tops by depth.
    let desk = surface("desk tops", &[part(m::PARQUET, 1.0, 0.3)])?;
    let screen = surface("fabric screens", &[part(m::VELOUR, 1.0, 0.05)])?;
    let column = surface("columns", &[part(m::HARD, 1.0, 0.0)])?;
    let storage = surface("pedestals and storage", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let hard = surface("frames", &[part(m::HARD, 1.0, 0.0)])?;
    let mut solids = Vec::new();
    // Six columns on the structural grid.
    for x in [6.0, 12.0, 18.0] {
        for y in [5.3, 10.7] {
            solids.push(block(
                (x - 0.225, x + 0.225),
                (y - 0.225, y + 0.225),
                (0.03, 2.87),
                &column,
            ));
        }
    }
    // Six banks of eight desks, back to back with a fabric screen between and a spine of drawer
    // pedestals under the middle, each place with its office chair facing the screen.
    let mut chairs = Vec::new();
    for x in [7.6, 14.2, 20.0] {
        for y in [1.5, 7.2] {
            solids.push(block((x, x + 1.6), (y, y + 4.8), (0.72, 0.75), &desk));
            solids.push(block(
                (x + 0.78, x + 0.82),
                (y + 0.05, y + 4.75),
                (0.78, 1.4),
                &screen,
            ));
            solids.push(block(
                (x + 0.5, x + 1.1),
                (y + 0.1, y + 4.7),
                (0.03, 0.66),
                &storage,
            ));
            for k in 0..4 {
                let c = y + 0.6 + 1.2 * k as f64;
                let across = (c - 0.25, c + 0.25);
                let z = (0.42, 0.48, 1.0);
                chairs.push(seat_facing_plus_x(
                    (x - 0.05, x - 0.5, x - 0.56),
                    z,
                    across,
                    &hard,
                ));
                chairs.push(seat_facing_minus_x(
                    (x + 1.65, x + 2.1, x + 2.16),
                    z,
                    across,
                    &hard,
                ));
            }
        }
    }
    solids.extend(seating("office chairs", m::MEDIUM_SEATS, 0.3, chairs)?);
    // A run of storage cabinets along the y = 0 wall.
    solids.push(block((8.0, 13.0), (0.05, 0.55), (0.03, 1.2), &storage));
    Ok(space(
        Room::extruded(&plan, size.z, [floor, ceiling, walls])?.with_solids(&solids)?,
        layout(size),
        1.5,
        "unoccupied desks",
        reported(
            Decay::T20,
            Target::Max {
                first: 1,
                last: 4,
                range: (0.44, 0.72),
            },
            "Keränen Table 3: 11 open learning spaces, a neighbour class; maximum T20 over 250 Hz–2 kHz",
        ),
        vec![
            "an office floor with its stair and lift core built into one side, and six columns on the structural grid as solids",
            "six banks of eight desks back to back: desk tops the parquet row with their monitors and clutter by depth (0.3 m), fabric screens velour, a spine of drawer pedestals under each (wood lining), 48 office chairs (the medium seats row over their area seen from above, the hard row over the rest, arms and castors by depth), and a run of storage cabinets, as solids",
            "absorbent ceiling tiles over 95 %, the light fittings set in them; carpet, blinds curtain; sills, convector casings and reveals by depth (0.5 m)",
        ],
    ))
}

pub fn school_corridor() -> Result<Space, Error> {
    // The lockers and the classroom doors in their recesses are geometry now: the walls are painted
    // block with pinboards and glazing.
    let walls = surface(
        "walls",
        &[
            part(m::BLOCK_PAINTED, 0.78, 0.1),
            part(m::PERFORATED_WOOD, 0.10, 0.05),
            part(m::GLASS, 0.12, 0.0),
        ],
    )?;
    let floor = surface("terrazzo", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?;
    let ceiling = surface(
        "ceiling",
        &[
            part(m::MINERAL_BOARD, 0.2, 0.0),
            part(m::PLASTERBOARD, 0.8, 0.0),
        ],
    )?;
    let recess = || -> Result<[Material; 3], Error> {
        Ok([
            surface("door recess floor", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?,
            surface("door head", &[part(m::BLOCK_PAINTED, 1.0, 0.0)])?,
            surface(
                "classroom door and reveals",
                &[
                    part(m::WOOD_LINING, 0.75, 0.0),
                    part(m::BLOCK_PAINTED, 0.25, 0.0),
                ],
            )?,
        ])
    };
    // The plan: a corridor 40 m by 2.4 m with classroom doors set 0.3 m back in recesses 1.2 m wide
    // and 2.1 m high, four on each side, staggered.
    let (south, north) = ([6.0, 14.0, 22.0, 30.0], [10.0, 18.0, 26.0, 34.0]);
    let mut plan = vec![(0.0, 0.0)];
    for c in south {
        plan.extend([(c - 0.6, 0.0), (c + 0.6, 0.0)]);
    }
    plan.extend([(40.0, 0.0), (40.0, 2.4)]);
    for c in north.iter().rev() {
        plan.extend([(c + 0.6, 2.4), (c - 0.6, 2.4)]);
    }
    plan.push((0.0, 2.4));
    let mut regions = vec![Region {
        plan,
        materials: [floor, ceiling, walls],
        height: 2.9,
    }];
    for c in south {
        regions.push(Region {
            plan: vec![
                (c - 0.6, -0.3),
                (c + 0.6, -0.3),
                (c + 0.6, 0.0),
                (c - 0.6, 0.0),
            ],
            materials: recess()?,
            height: 2.1,
        });
    }
    for c in north {
        regions.push(Region {
            plan: vec![
                (c - 0.6, 2.4),
                (c + 0.6, 2.4),
                (c + 0.6, 2.7),
                (c - 0.6, 2.7),
            ],
            materials: recess()?,
            height: 2.1,
        });
    }
    let lockers = surface("lockers", &[part(m::HARD, 1.0, 0.05)])?;
    let bulkhead = surface("fire-door bulkhead", &[part(m::PLASTERBOARD, 1.0, 0.0)])?;
    let solids = [
        // Banks of steel lockers between the doors, two on each side.
        block((15.0, 21.0), (0.03, 0.41), (0.03, 1.83), &lockers),
        block((31.0, 37.0), (0.03, 0.41), (0.03, 1.83), &lockers),
        block((11.0, 17.0), (1.99, 2.37), (0.03, 1.83), &lockers),
        block((27.0, 33.0), (1.99, 2.37), (0.03, 1.83), &lockers),
        // The bulkhead over a pair of fire doors held open across the corridor.
        block((23.9, 24.1), (0.03, 2.37), (2.15, 2.87), &bulkhead),
    ];
    Ok(space(
        Room::stepped_regions(&regions)?.with_solids(&solids)?,
        layout(v(40.0, 2.4, 2.9)),
        3.0,
        "empty, doors closed",
        reported(
            Decay::T30,
            mid((0.8, 1.6)),
            "estimate: no published measurement",
        ),
        vec![
            "eight classroom doors set back in recesses 0.3 m deep (wood lining), staggered on the two sides; four banks of steel lockers (the hard row) and the bulkhead over a pair of fire doors held open, as solids",
            "painted block walls with pinboards (perforated wood) on a tenth and glazing; absorbent tiles over a fifth of the ceiling",
        ],
    ))
}

pub fn library_reading_room() -> Result<Space, Error> {
    let size = v(30.0, 18.0, 7.0);
    let walls = surface(
        "walls",
        &[
            part(m::WOOD_LINING, 0.45, 0.3),
            part(m::PLASTER, 0.35, 0.3),
            part(m::GLASS, 0.20, 0.0),
        ],
    )?;
    let floor = surface("floor", &[part(m::CARPET, 1.0, 0.01)])?;
    let ceiling = surface(
        "ceiling",
        &[
            part(m::PLASTER, 0.55, 0.5),
            part(m::MINERAL_BOARD, 0.45, 0.0),
        ],
    )?;
    let stack = surface("book stacks", &[part(m::WOOD_LINING, 1.0, 0.3)])?;
    let table = surface("reading table tops", &[part(m::PARQUET, 1.0, 0.0)])?;
    let gallery = surface(
        "gallery",
        &[part(m::WOOD_FLOOR, 0.5, 0.0), part(m::PLASTER, 0.5, 0.0)],
    )?;
    let parapet = surface("gallery parapet", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let column = surface("gallery columns", &[part(m::HARD, 1.0, 0.0)])?;
    let hard = surface("frames", &[part(m::HARD, 1.0, 0.0)])?;
    let mut solids = vec![
        // A gallery 2 m deep at 3 m around three walls, with its parapet; the walls are shelved
        // above and below it.
        block((0.05, 27.9), (0.05, 2.05), (3.0, 3.25), &gallery),
        block((0.05, 27.9), (1.95, 2.05), (3.3, 4.3), &parapet),
        block((0.05, 27.9), (15.95, 17.95), (3.0, 3.25), &gallery),
        block((0.05, 27.9), (15.95, 16.05), (3.3, 4.3), &parapet),
        block((27.95, 29.95), (0.05, 17.95), (3.0, 3.25), &gallery),
        block((27.95, 28.05), (2.1, 15.9), (3.3, 4.3), &parapet),
    ];
    // Columns under the gallery's edge.
    for x in [4.0, 9.0, 14.0, 19.0, 24.0] {
        solids.push(block(
            (x - 0.15, x + 0.15),
            (1.7, 2.0),
            (0.05, 2.95),
            &column,
        ));
        solids.push(block(
            (x - 0.15, x + 0.15),
            (16.0, 16.3),
            (0.05, 2.95),
            &column,
        ));
    }
    for y in [6.0, 12.0] {
        solids.push(block(
            (28.0, 28.3),
            (y - 0.15, y + 0.15),
            (0.05, 2.95),
            &column,
        ));
    }
    // Five rows of double-sided book stacks in the far half, broken by a cross aisle where the
    // far listener stands.
    for x in [17.0, 19.4, 21.8, 24.8, 27.0] {
        for y in [(3.0, 9.2), (11.2, 15.0)] {
            solids.push(block((x, x + 0.6), y, (0.05, 2.25), &stack));
        }
    }
    // Three reading tables, each with four chairs a side facing it.
    let mut chairs = Vec::new();
    for x in [6.9, 9.8, 14.4] {
        solids.push(block((x, x + 1.2), (5.0, 10.0), (0.72, 0.76), &table));
        for k in 0..4 {
            let c = 5.625 + 1.25 * k as f64;
            let across = (c - 0.25, c + 0.25);
            let z = (0.42, 0.48, 1.0);
            chairs.push(seat_facing_plus_x(
                (x - 0.05, x - 0.5, x - 0.56),
                z,
                across,
                &hard,
            ));
            chairs.push(seat_facing_minus_x(
                (x + 1.25, x + 1.7, x + 1.76),
                z,
                across,
                &hard,
            ));
        }
    }
    solids.extend(seating("reading chairs", m::MEDIUM_SEATS, 0.1, chairs)?);
    Ok(space(
        boxed(size, &walls, floor, ceiling)?.with_solids(&solids)?,
        layout(size),
        3.0,
        "unoccupied tables and reading chairs",
        reported(
            Decay::T30,
            mid((0.9, 1.4)),
            "estimate: no published measurement",
        ),
        vec![
            "a gallery 2 m deep at 3 m around three walls, with a timber parapet, on twelve columns, as solids; the walls shelved with books (wood lining, 0.3 m rough) above and below it",
            "five rows of double-sided book stacks broken by a cross aisle (the far listener stands in it), three reading tables (the parquet row) and 24 reading chairs (the medium seats row over their area seen from above, the hard row over the rest) as solids; no row for books, so a stack is wood lining 0.3 m rough",
        ],
    ))
}

pub fn museum_gallery() -> Result<Space, Error> {
    let size = v(40.0, 12.0, 8.7);
    // The pilasters and partitions are solids now; the walls keep their skirtings and architraves
    // by depth.
    let walls = surface(
        "walls",
        &[
            part(m::PLASTER, 0.85, 0.1),
            part(m::PLASTERBOARD, 0.15, 0.1),
        ],
    )?;
    let floor = surface("floor", &[part(m::PARQUET, 1.0, 0.0)])?;
    let cove = surface("coves and ceiling margins", &[part(m::PLASTER, 1.0, 0.0)])?;
    // The laylight between deep coffers: its fabric over an absorbent void is the glass wool row.
    let laylight = surface(
        "laylight",
        &[part(m::GLASS_WOOL, 0.55, 0.8), part(m::PLASTER, 0.45, 0.8)],
    )?;
    // Cross-section in (y, z): walls to 6.5 m, a cove 1 m in to a flat margin at 7.5 m, and a
    // laylight 6 m wide raised in a lantern to 8.7 m.
    let section = [
        ((0.0, 0.0), 0),
        ((12.0, 0.0), 1),
        ((12.0, 6.5), 2),
        ((11.0, 7.5), 2),
        ((9.0, 7.5), 2),
        ((9.0, 8.7), 3),
        ((3.0, 8.7), 2),
        ((3.0, 7.5), 2),
        ((1.0, 7.5), 2),
        ((0.0, 6.5), 1),
    ];
    let pilaster = surface("pilasters", &[part(m::PLASTER, 1.0, 0.0)])?;
    let case = surface(
        "display cases",
        &[
            part(m::PLATE_GLASS, 0.7, 0.0),
            part(m::WOOD_LINING, 0.3, 0.0),
        ],
    )?;
    let partition = surface("partitions", &[part(m::PLASTERBOARD, 1.0, 0.0)])?;
    let stone = surface("plinths and bronzes", &[part(m::HARD, 1.0, 0.0)])?;
    let hard = surface("frames", &[part(m::HARD, 1.0, 0.0)])?;
    // Seven pilasters along each long wall.
    let mut solids = pilasters_and_ribs(
        size,
        Axis::X,
        (2.0, 38.0),
        7,
        (0.6, 0.25, (0.35, 6.2)),
        (0, (0.0, 0.0), 0.0),
        &pilaster,
        &pilaster,
    );
    solids.extend(row_of_blocks(
        6,
        Axis::X,
        (3.4, 34.6),
        1.2,
        (1.0, 2.2),
        (0.15, 2.0),
        &case,
    ));
    solids.extend(row_of_blocks(
        6,
        Axis::X,
        (3.4, 34.6),
        1.2,
        (9.8, 11.0),
        (0.15, 2.0),
        &case,
    ));
    solids.extend(seating(
        "benches",
        m::WOODEN_CHAIRS,
        0.0,
        row_of_blocks(
            4,
            Axis::X,
            (11.2, 36.8),
            1.6,
            (5.6, 6.4),
            (0.15, 0.5),
            &hard,
        ),
    )?);
    solids.extend([
        // Two freestanding partitions dividing the length into bays.
        block((12.6, 12.8), (0.6, 4.2), (0.05, 3.8), &partition),
        block((24.8, 25.0), (7.8, 11.4), (0.05, 3.8), &partition),
        // Two plinths, each with a bronze on it.
        block((19.6, 20.4), (2.8, 3.6), (0.05, 1.0), &stone),
        block((19.8, 20.2), (3.0, 3.4), (1.05, 1.9), &stone),
        block((31.6, 32.4), (8.4, 9.2), (0.05, 1.0), &stone),
        block((31.8, 32.2), (8.6, 9.0), (1.05, 1.9), &stone),
    ]);
    Ok(space(
        swept(
            Axis::X,
            &section,
            size.x,
            1,
            vec![floor, walls, cove, laylight],
        )?
        .with_solids(&solids)?,
        layout(size),
        10.0,
        "empty gallery",
        reported(
            Decay::T30,
            mid((2.5, 4.0)),
            "estimate: no published measurement",
        ),
        vec![
            "a top-lit gallery: plaster walls to 6.5 m, coves, and a laylight 6 m wide raised in a lantern, its fabric over an absorbent void the glass wool row between deep coffers (0.8 m)",
            "seven pilasters along each long wall, two freestanding plasterboard partitions, twelve glazed cases, four benches (the wooden chairs row over their tops, the hard row over the rest) and two plinths with bronzes, as solids",
        ],
    ))
}

/// A chair or bench facing +x: [`seat_facing_minus_x`]'s L mirrored. `x` runs from the seat's
/// front edge back through the back's front face to its rear, decreasing.
fn seat_facing_plus_x(
    x: (f64, f64, f64),
    z: (f64, f64, f64),
    y: (f64, f64),
    material: &Material,
) -> Prism {
    // The section's points are the same for either facing; only their order along x differs.
    seat_facing_minus_x(x, z, y, material)
}

/// A chair facing +y or −y, whose L a prism swept along y cannot hold: its seat over `x` × `seat`
/// between the heights `z.0` and `z.1`, and its back over `x` × `back`, clear of the seat in y,
/// from `z.1` to `z.2`.
fn chair_along_y(
    x: (f64, f64),
    seat: (f64, f64),
    back: (f64, f64),
    z: (f64, f64, f64),
    material: &Material,
) -> [Prism; 2] {
    [
        block(x, seat, (z.0, z.1), material),
        block(x, back, (z.1, z.2), material),
    ]
}

/// The area of `prisms`' faces, m²: each section's perimeter times its length, and its two ends.
fn faces_area(prisms: &[Prism]) -> f64 {
    prisms
        .iter()
        .map(|p| {
            let n = p.section.len();
            let (mut perimeter, mut twice_area) = (0.0, 0.0);
            for i in 0..n {
                let (a, b) = (p.section[i], p.section[(i + 1) % n]);
                perimeter += (b.0 - a.0).hypot(b.1 - a.1);
                twice_area += a.0 * b.1 - b.0 * a.1;
            }
            perimeter * (p.y.1 - p.y.0) + twice_area.abs()
        })
        .sum()
}

/// The area `prisms` cover seen from above, m².
fn footprint(prisms: &[Prism]) -> f64 {
    prisms
        .iter()
        .map(|p| {
            let (lo, hi) = p
                .section
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &(x, _)| {
                    (lo.min(x), hi.max(x))
                });
            (hi - lo) * (p.y.1 - p.y.0)
        })
        .sum()
}

/// Seating or bedding `prisms` given one surface, replacing their own: `row`, which is measured
/// per floor area, over the share of their faces that is their area seen from above, `depth` m
/// rough, and the hard row over the rest, so that the row is counted once.
fn seating(
    label: &str,
    row: m::Row,
    depth: f64,
    mut prisms: Vec<Prism>,
) -> Result<Vec<Prism>, Error> {
    let share = footprint(&prisms) / faces_area(&prisms);
    let material = surface(
        label,
        &[part(row, share, depth), part(m::HARD, 1.0 - share, 0.0)],
    )?;
    for p in &mut prisms {
        p.material = material.clone();
    }
    Ok(prisms)
}
