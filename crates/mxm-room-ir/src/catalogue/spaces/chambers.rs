use std::collections::HashMap;

use super::*;

pub fn echo_chamber() -> Result<Space, Error> {
    // Sealed cast concrete throughout, the concrete row on every face: the door that was a share
    // of these walls is in its recess below.
    let concrete = |label: &str| surface(label, &[part(m::CONCRETE_FLOOR, 1.0, 0.0)]);
    let (walls, floor, ceiling) = (concrete("walls")?, concrete("floor")?, concrete("ceiling")?);
    let plane = (2.8, 0.06, 0.04);
    // The door at the back of a recess in the far long wall, near the loudspeaker's end.
    let ([d0, d1], recess) = door_recess((4.8, 4.1), (0.3, 3.7), (2.9, 3.8), 0.3);
    let room = sloped_regions(&[
        Sloped {
            plan: vec![(0.0, 0.0), (5.2, 0.3), (4.8, 4.1), d0, d1, (0.3, 3.7)],
            plane,
            materials: [floor, ceiling, walls],
        },
        Sloped {
            plan: recess,
            plane: (2.1, 0.0, 0.0),
            materials: doorway(m::CONCRETE_FLOOR)?,
        },
    ])?;
    let source = v(1.0, 1.2, 1.4);
    // A round column 0.5 m across, off the room's middle and clear of the line from the
    // loudspeaker to the microphones; the cabinet behind the centre source, facing them.
    let column = ring((2.9, 1.55), 0.25, 10);
    let top = under_plane(plane, &column) - GAP;
    let uprights = [
        Upright {
            plan: column,
            z: (GAP, top),
            material: concrete("column")?,
        },
        loudspeaker(source, (3.0, 2.0), (0.4, 0.3, 0.55), &cabinet()?),
    ];
    Ok(Space {
        room: furnish(room, &uprights, &[])?,
        air: Air::standard(),
        sources: sources(source, v(1.28, 0.78, 1.4), v(0.72, 1.62, 1.4)),
        positions: positions(v(2.8, 2.4, 1.6), v(4.0, 3.2, 2.0)),
        non_diffuse: false,
        seam_hz: Some(250.0),
        max_time_s: 7.5,
        occupancy: "empty chamber, a loudspeaker and microphones",
        reference: reported(
            Decay::T30,
            mid((3.0, 5.0)),
            "estimate (research notes §7): press and vendor statements only",
        ),
        notes: vec![
            "no two surfaces parallel: splayed walls under a sloping ceiling, all of sealed cast concrete: the concrete floor row, the published row for concrete, stands in on the walls and ceiling too",
            "a free-standing round concrete column, 0.5 m across, off the middle and clear of the line from the loudspeaker to the microphones",
            "the door (the wood lining row stands for it) at the back of a recess 0.3 m deep with a 2.1 m head, its reveals concrete",
            "the loudspeaker's cabinet behind the centre source as a solid, its stand left out; the microphones on their stands are the receivers",
            "seam chosen at 250 Hz, below the Schroeder frequency (about 470 Hz): at 400 Hz the wave solver would take half an hour per source",
        ],
    })
}

pub fn small_echo_chamber() -> Result<Space, Error> {
    let walls = surface("walls", &[part(m::HARD, 1.0, 0.0)])?;
    let floor = surface("floor", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?;
    let ceiling = surface("ceiling", &[part(m::HARD, 1.0, 0.0)])?;
    let plane = (2.3, 0.05, 0.035);
    // The door in the far end wall, 0.8 m wide; a wing wall 0.15 m thick projects 0.85 m from the
    // back wall, leaning, so that the room folds round it.
    let ([d0, d1], recess) = door_recess((3.8, 0.2), (3.5, 3.0), (0.6, 1.4), 0.25);
    let room = sloped_regions(&[
        Sloped {
            plan: vec![
                (0.0, 0.0),
                (3.8, 0.2),
                d0,
                d1,
                (3.5, 3.0),
                (1.95, 2.859),
                (1.92, 2.0),
                (1.77, 2.0),
                (1.8, 2.845),
                (0.2, 2.7),
            ],
            plane,
            materials: [floor, ceiling, walls],
        },
        Sloped {
            plan: recess,
            plane: (2.0, 0.0, 0.0),
            materials: doorway(m::HARD)?,
        },
    ])?;
    let source = v(0.8, 1.1, 1.3);
    let uprights = [loudspeaker(
        source,
        (1.0, 0.4),
        (0.34, 0.26, 0.48),
        &cabinet()?,
    )];
    Ok(Space {
        seam_hz: Some(250.0),
        ..space(
            furnish(room, &uprights, &[])?,
            (
                sources(source, v(0.8, 0.7, 1.3), v(0.8, 1.5, 1.3)),
                positions(v(2.0, 1.6, 1.4), v(2.9, 2.1, 1.7)),
            ),
            5.0,
            "empty chamber, a loudspeaker and microphones",
            reported(
                Decay::T30,
                mid((1.5, 3.0)),
                "estimate: smaller than the survey's 57 m³ chamber at 3–3.5 s (survey row 9)",
            ),
            vec![
                "no two surfaces parallel: splayed walls under a sloping ceiling, hard-finished masonry (the hard row) over a concrete floor",
                "a wing wall 0.15 m thick projecting 0.85 m from the back wall, leaning, clear of the line to the microphones",
                "the door (the wood lining row stands for it) at the back of a recess 0.25 m deep with a 2.0 m head, in the far end wall",
                "the loudspeaker's cabinet behind the centre source as a solid, its stand left out; the microphones on their stands are the receivers",
                "seam chosen at 250 Hz, below the Schroeder frequency, for cost",
            ],
        )
    })
}

pub fn large_echo_chamber() -> Result<Space, Error> {
    // The door is a share of the back wall: it opens off the landing below, 0.54 m above the floor.
    let walls = surface(
        "walls",
        &[part(m::HARD, 0.98, 0.0), part(m::WOOD_LINING, 0.02, 0.0)],
    )?;
    let floor = surface("floor", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?;
    let ceiling = surface("ceiling", &[part(m::HARD, 1.0, 0.0)])?;
    let plane = (3.4, 0.08, 0.05);
    // A wing wall 0.2 m thick projects 1.8 m from the near long wall, leaning, between the
    // loudspeaker's end and the rest of the room.
    let plan = [
        (0.0, 0.0),
        (2.8, 0.1366),
        (2.65, 1.95),
        (2.85, 1.95),
        (3.0, 0.1463),
        (8.2, 0.4),
        (7.8, 6.8),
        (0.3, 6.2),
    ];
    let room = under_sloping_ceiling(&plan, plane, [floor, ceiling, walls])?;
    let concrete = surface("columns, landing and steps", &[part(m::HARD, 1.0, 0.0)])?;
    let source = v(1.4, 3.0, 1.5);
    // Two round columns 0.5 m across carry the roof slab, either side of the line from the
    // loudspeaker to the far microphone.
    let mut uprights: Vec<Upright> = [(4.5, 2.0), (4.5, 4.7)]
        .into_iter()
        .map(|c| {
            let column = ring(c, 0.25, 10);
            let top = under_plane(plane, &column) - GAP;
            Upright {
                plan: column,
                z: (GAP, top),
                material: concrete.clone(),
            }
        })
        .collect();
    uprights.push(loudspeaker(
        source,
        (1.0, 0.0),
        (0.5, 0.4, 0.7),
        &cabinet()?,
    ));
    // The door's landing along the back wall, 0.54 m up, and two steps down from it.
    let steps = Prism {
        section: vec![
            (6.0, GAP),
            (7.7, GAP),
            (7.7, 0.54),
            (6.6, 0.54),
            (6.6, 0.36),
            (6.3, 0.36),
            (6.3, 0.18),
            (6.0, 0.18),
        ],
        y: (5.45, 6.55),
        material: concrete,
    };
    Ok(Space {
        seam_hz: Some(150.0),
        ..space(
            furnish(room, &uprights, &[steps])?,
            (
                sources(source, v(1.4, 2.2, 1.5), v(1.4, 3.8, 1.5)),
                positions(v(4.2, 2.7, 1.6), v(6.8, 4.1, 2.2)),
            ),
            9.0,
            "empty chamber, a loudspeaker and microphones",
            reported(
                Decay::T30,
                mid((3.5, 5.5)),
                "estimate: larger than the survey's 57 m³ chamber at 3–3.5 s, up to 5 s (survey row 9)",
            ),
            vec![
                "no two surfaces parallel: splayed walls under a sloping ceiling, hard-finished masonry (the hard row) over a concrete floor",
                "a wing wall 0.2 m thick projecting 1.8 m from the near long wall, and two round concrete columns 0.5 m across carrying the roof slab",
                "the door (the wood lining row stands for it, 2 % of the walls) opens off a concrete landing 0.54 m up the back wall, with two steps down, as a solid",
                "the loudspeaker's cabinet behind the centre source as a solid, its stand left out; the microphones on their stands are the receivers",
                "seam chosen at 150 Hz, below the Schroeder frequency, for cost",
            ],
        )
    })
}

pub fn tiled_chamber() -> Result<Space, Error> {
    let walls = surface("walls", &[part(m::TILE, 1.0, 0.0)])?;
    let floor = surface("floor", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?;
    let ceiling = surface("ceiling", &[part(m::TILE, 1.0, 0.0)])?;
    let plane = (2.6, 0.05, 0.04);
    let ([d0, d1], recess) = door_recess((0.0, 0.0), (4.6, 0.3), (0.45, 1.25), 0.3);
    let room = sloped_regions(&[
        Sloped {
            plan: vec![(0.0, 0.0), d0, d1, (4.6, 0.3), (4.3, 3.6), (0.2, 3.3)],
            plane,
            materials: [floor, ceiling, walls],
        },
        Sloped {
            plan: recess,
            plane: (2.1, 0.0, 0.0),
            materials: doorway(m::TILE)?,
        },
    ])?;
    // Glazed stoneware drain pipes stood on end about the room to break up its modes, in stacks of
    // one to three lengths; their bores are left out.
    let stoneware = surface("glazed stoneware pipes", &[part(m::TILE, 1.0, 0.0)])?;
    let source = v(1.0, 1.6, 1.4);
    let mut uprights: Vec<Upright> = [
        ((2.9, 0.8), 0.225, 1.8),
        ((3.3, 3.0), 0.225, 1.2),
        ((1.8, 2.85), 0.19, 1.5),
        ((3.95, 1.15), 0.19, 0.95),
    ]
    .into_iter()
    .map(|(c, r, h)| Upright {
        plan: ring(c, r, 10),
        z: (GAP, h),
        material: stoneware.clone(),
    })
    .collect();
    uprights.push(loudspeaker(
        source,
        (1.0, 0.25),
        (0.4, 0.3, 0.55),
        &cabinet()?,
    ));
    Ok(Space {
        seam_hz: Some(200.0),
        ..space(
            furnish(room, &uprights, &[])?,
            (
                sources(source, v(1.0, 1.1, 1.4), v(1.0, 2.1, 1.4)),
                positions(v(2.5, 1.5, 1.5), v(3.6, 2.3, 1.8)),
            ),
            8.0,
            "empty chamber, a loudspeaker and microphones",
            reported(
                Decay::T30,
                mid((4.0, 7.0)),
                "estimate: a glazed chamber, longer and brighter than the survey's concrete one at 3–3.5 s (survey row 9)",
            ),
            vec![
                "glazed tile walls and ceiling over a concrete floor; splayed walls under a sloping ceiling, no two surfaces parallel",
                "four glazed stoneware drain pipes, 0.38–0.45 m across and 0.95–1.8 m tall, stood on end about the room as solids (the glazed tile row), their bores left out",
                "the door (the wood lining row stands for it) at the back of a recess 0.3 m deep with a 2.1 m head, its reveals tiled",
                "the loudspeaker's cabinet behind the centre source as a solid, its stand left out; the microphones on their stands are the receivers",
                "seam chosen at 200 Hz, below the Schroeder frequency, for cost",
            ],
        )
    })
}

pub fn water_tank() -> Result<Space, Error> {
    // Water-retaining concrete, smooth and sealed below the top water level 4.4 m up (the concrete
    // row), plain concrete in the freeboard above it and on the roof slab's soffit (the hard row).
    let floor = surface(
        "floor",
        &[part(m::WATER, 0.8, 0.0), part(m::CONCRETE_FLOOR, 0.2, 0.05)],
    )?;
    let wetted = |label: &str| {
        surface(
            label,
            &[part(m::CONCRETE_FLOOR, 0.8, 0.0), part(m::HARD, 0.2, 0.0)],
        )
    };
    let soffit = surface("roof slab and drop panel", &[part(m::HARD, 1.0, 0.0)])?;
    let room = Room::extruded(
        &ring((4.0, 4.0), 4.0, 16),
        5.5,
        [floor, soffit.clone(), wetted("walls")?],
    )?;
    // The roof slab's central column, 0.6 m across, under a square drop panel 1.6 m wide.
    let column = Upright {
        plan: ring((4.0, 4.0), 0.3, 12),
        z: (GAP, 5.02),
        material: wetted("column")?,
    };
    let head = block((3.2, 4.8), (3.2, 4.8), (5.06, 5.5 - GAP), &soffit);
    Ok(Space {
        seam_hz: Some(120.0),
        ..space(
            furnish(room, &[column], &[head])?,
            (
                sources(v(1.8, 4.0, 1.6), v(1.8, 3.2, 1.6), v(1.8, 4.8, 1.6)),
                positions(v(3.0, 3.1, 1.6), v(6.0, 5.4, 3.8)),
            ),
            17.0,
            "drained to a shallow water floor",
            reported(
                Decay::T30,
                mid((6.0, 10.0)),
                "estimate: a concrete tank, no published measurement (survey row 25)",
            ),
            vec![
                "a sixteen-sided concrete cylinder, 8 m across and 5.5 m high, under a flat roof slab; smooth sealed water-retaining concrete below the top water level 4.4 m up, the concrete floor row standing in on the walls, plain concrete (the hard row) in the freeboard and on the roof",
                "the slab's central column, 0.6 m across, and its square drop panel, 1.6 m wide, as solids; the access ladder and pipework are left out",
                "the near position moved off the column, between it and the sources; the far microphone hung from the roof hatch, clear of the column",
                "seam chosen at 120 Hz, below the Schroeder frequency, for cost",
                "the render ends at 10 s with a 0.5 s fade; metrics come from the uncapped render",
            ],
        )
    })
}

pub fn cistern() -> Result<Space, Error> {
    let size = v(18.0, 10.0, 5.0);
    let (bays, spring, rise) = ((6, 3), 3.8, 1.5);
    let walls = surface(
        "walls",
        &[part(m::PLASTER, 0.9, 0.05), part(m::BRICK, 0.1, 0.05)],
    )?;
    let floor = surface(
        "floor",
        &[part(m::WATER, 0.75, 0.0), part(m::SANDSTONE, 0.25, 0.0)],
    )?;
    let vaults = surface(
        "cross vaults",
        &[part(m::BRICK, 0.2, 0.1), part(m::PLASTER, 0.8, 0.1)],
    )?;
    let room = groin_vaulted(
        bays,
        (size.x / bays.0 as f64, size.y / bays.1 as f64),
        (spring, rise),
        [floor, walls, vaults],
    )?;
    // Rendered brick piers, 0.6 m square, under each inner springing point of the vaults.
    let pier = surface("piers", &[part(m::PLASTER, 1.0, 0.05)])?;
    let mut solids = Vec::new();
    for i in 1..bays.0 {
        for j in 1..bays.1 {
            let (x, y) = (
                size.x * i as f64 / bays.0 as f64,
                size.y * j as f64 / bays.1 as f64,
            );
            solids.push(block(
                (x - 0.3, x + 0.3),
                (y - 0.3, y + 0.3),
                (GAP, spring - GAP),
                &pier,
            ));
        }
    }
    // Stone steps down from the door in the near end wall: a landing 2 m up and ten steps along
    // the y = 10 wall to the floor.
    let stone = surface("steps", &[part(m::SANDSTONE, 1.0, 0.0)])?;
    solids.push(Prism {
        section: stair(0.06, (4.1, 0.3), (10, 0.2)),
        y: (8.95, size.y - 0.05),
        material: stone,
    });
    Ok(space(
        Room::with_solids(room, &solids)?,
        layout(size),
        9.0,
        "a shallow pool of water",
        reported(
            Decay::T30,
            mid((3.0, 6.0)),
            "estimate: a rendered brick cistern, no published measurement (survey row 25)",
        ),
        vec![
            "eighteen bays of brick cross vaults, 3 by 3.3 m, springing at 3.8 m and rising 1.5 m, each web in two planar strips a side; the walls rise into lunettes under them",
            "ten rendered brick piers, 0.6 m square, under the vaults' inner springing points, and stone steps from a door in the near end wall down to the water, as solids",
            "hydraulic render, the smooth plaster row, on the piers and over most of the walls and vaults, exposed brick on a tenth of the walls and a fifth of the vaults; joints by depth (0.05–0.1 m)",
        ],
    ))
}

pub fn grain_silo() -> Result<Space, Error> {
    let floor = surface("floor", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?;
    let concrete = surface("concrete", &[part(m::HARD, 1.0, 0.0)])?;
    let room = silo(
        (3.0, 16),
        (1.4, 1.0),
        (22.0, 1.2),
        [floor, concrete.clone(), concrete],
    )?;
    Ok(Space {
        seam_hz: Some(100.0),
        ..space(
            room,
            (
                sources(v(1.4, 3.0, 1.6), v(1.4, 2.4, 1.6), v(1.4, 3.6, 1.6)),
                positions(v(3.2, 2.8, 1.6), v(4.0, 3.5, 12.0)),
            ),
            17.0,
            "empty",
            reported(
                Decay::T30,
                mid((5.0, 9.0)),
                "estimate: an empty concrete silo, no published measurement",
            ),
            vec![
                "a sixteen-sided concrete cylinder, 6 m across and 22 m high to its eaves, under a conical roof rising 1.2 m to its apex",
                "a sloped concrete fill, 1 m high at the wall, runs down to a flat floor 2.8 m across round the discharge; the filling hatch, the ladder and the discharge gate are left out",
                "near: at the foot, beside the source; far: a microphone hung 12 m up",
                "seam chosen at 100 Hz, below the Schroeder frequency, for cost",
                "the render ends at 10 s with a 0.5 s fade; metrics come from the uncapped render",
            ],
        )
    })
}

pub fn rock_cave() -> Result<Space, Error> {
    let floor = surface(
        "rubble floor",
        &[part(m::SANDSTONE, 0.6, 0.3), part(m::BALLAST, 0.4, 0.2)],
    )?;
    let ceiling = surface(
        "rock roof",
        &[
            part(m::SANDSTONE, 0.6, 0.8),
            part(m::BLOCK_COARSE, 0.4, 0.6),
        ],
    )?;
    let walls = surface(
        "rock walls",
        &[
            part(m::SANDSTONE, 0.45, 0.8),
            part(m::BLOCK_COARSE, 0.55, 0.6),
        ],
    )?;
    let plan = [
        (0.0, 2.0),
        (4.0, 0.0),
        (11.0, 0.5),
        (15.0, 3.0),
        (16.0, 8.0),
        (12.0, 11.5),
        (6.0, 12.0),
        (1.5, 10.0),
        (0.0, 6.0),
    ];
    // Walls rising 3.4–5.0 m to the spring of an irregular dome with two high points, 8.3 m and
    // 8.9 m up; each wall's roof facet runs to the nearer one.
    let tops = [3.6, 4.0, 4.4, 4.8, 5.0, 4.6, 4.2, 3.8, 3.4];
    let apexes = [(5.5, 6.0, 8.3), (11.0, 6.5, 8.9)];
    let room = domed_cave(
        &plan,
        &tops,
        apexes,
        &[0, 0, 1, 1, 1, 1, 0, 0, 0],
        [floor, ceiling, walls],
    )?;
    let boulder = surface(
        "boulders",
        &[
            part(m::SANDSTONE, 0.7, 0.6),
            part(m::BLOCK_COARSE, 0.3, 0.4),
        ],
    )?;
    let wedge = |x: (f64, f64), z: (f64, f64), y: (f64, f64)| Prism {
        section: vec![(x.0, z.0), (x.1, z.0), (0.5 * (x.0 + x.1), z.1)],
        y,
        material: boulder.clone(),
    };
    let slab = |x: (f64, f64), z: (f64, f64), y: (f64, f64)| Prism {
        section: vec![(x.0, z.1), (x.1, z.1), (0.5 * (x.0 + x.1), z.0)],
        y,
        material: boulder.clone(),
    };
    let scree = surface(
        "scree",
        &[part(m::BALLAST, 0.5, 0.2), part(m::SANDSTONE, 0.5, 0.4)],
    )?;
    let solids = [
        wedge((2.6, 4.4), (0.25, 1.9), (2.6, 4.0)),
        wedge((4.6, 6.2), (0.25, 1.4), (8.4, 10.0)),
        wedge((9.0, 10.8), (0.25, 2.1), (2.2, 3.6)),
        wedge((11.2, 13.0), (0.25, 1.6), (6.4, 8.2)),
        wedge((8.2, 9.6), (0.25, 1.2), (9.0, 10.4)),
        slab((3.4, 6.0), (4.3, 5.9), (5.6, 7.0)),
        slab((9.4, 12.0), (4.7, 6.3), (4.2, 5.4)),
        // A scree slope against the east wall, rising 1.6 m to it.
        Prism {
            section: vec![(13.3, GAP), (14.95, GAP), (14.95, 1.6)],
            y: (3.6, 7.6),
            material: scree,
        },
    ];
    // A flowstone column from floor to roof, 1 m across, and a stalagmite 2.4 m tall.
    let flowstone = surface(
        "flowstone",
        &[
            part(m::SANDSTONE, 0.8, 0.3),
            part(m::BLOCK_COARSE, 0.2, 0.3),
        ],
    )?;
    let uprights = [
        Upright {
            plan: ring((13.0, 9.0), 0.5, 8),
            z: (GAP, 5.4),
            material: flowstone.clone(),
        },
        Upright {
            plan: ring((7.6, 3.0), 0.35, 8),
            z: (GAP, 2.4),
            material: flowstone,
        },
    ];
    Ok(space(
        furnish(room, &uprights, &solids)?,
        (
            sources(v(3.5, 6.0, 1.6), v(3.5, 4.8, 1.6), v(3.5, 7.2, 1.6)),
            positions(v(7.0, 5.6, 1.6), v(12.5, 7.2, 1.8)),
        ),
        3.0,
        "empty",
        reported(
            Decay::T30,
            mid((1.2, 1.2)),
            "survey row 25: one limestone chamber, 1.2 s",
        ),
        vec![
            "a chamber of nine rock walls, 3.4–5.0 m high, under an irregular dome of eighteen planar facets with two high points, 8.3 and 8.9 m up",
            "five boulders and two hanging rock slabs at angles, a scree slope against the east wall, a flowstone column and a stalagmite, as solids; the walls and roof keep their smaller relief by depth (0.6–0.8 m)",
            "no row for rock: rough sandstone and coarse unpainted block stand in, scree the ballast row",
        ],
    ))
}

pub fn catacomb() -> Result<Space, Error> {
    const HEIGHT: f64 = 2.3;
    let gallery = || -> Result<[Material; 3], Error> {
        Ok([
            surface("floor", &[part(m::SANDSTONE, 1.0, 0.0)])?,
            surface("roof", &[part(m::SANDSTONE, 1.0, 0.3)])?,
            surface(
                "gallery walls",
                &[part(m::SANDSTONE, 0.6, 0.5), part(m::BRICK, 0.4, 0.5)],
            )?,
        ])
    };
    let cubiculum = || -> Result<[Material; 3], Error> {
        Ok([
            surface("cubiculum floor", &[part(m::SANDSTONE, 1.0, 0.0)])?,
            surface("cubiculum vault", &[part(m::SANDSTONE, 1.0, 0.4)])?,
            surface(
                "cubiculum walls",
                &[part(m::SANDSTONE, 0.7, 0.4), part(m::BRICK, 0.3, 0.4)],
            )?,
        ])
    };
    let passage = || -> Result<[Material; 3], Error> {
        Ok([
            surface("doorway floor", &[part(m::SANDSTONE, 1.0, 0.0)])?,
            surface("doorway head", &[part(m::SANDSTONE, 1.0, 0.0)])?,
            surface("doorway reveals", &[part(m::SANDSTONE, 1.0, 0.0)])?,
        ])
    };
    let region = |plan: Vec<(f64, f64)>, materials, height| Region {
        plan,
        materials,
        height,
    };
    // A crossing 2.2 m square and four galleries off it, meeting vertex to vertex; two cubicula
    // (burial chambers) off the long east gallery through doorways in its 0.4 m rock walls; and at
    // the west gallery's end a stairwell, 4.1 m high, where the steps come down from the surface.
    let regions = [
        region(
            vec![(14.0, 10.0), (16.2, 10.0), (16.2, 12.2), (14.0, 12.2)],
            gallery()?,
            HEIGHT,
        ),
        region(
            vec![
                (16.2, 10.0),
                (26.0, 10.0),
                (27.0, 10.0),
                (32.0, 10.0),
                (32.0, 12.2),
                (22.0, 12.2),
                (21.0, 12.2),
                (16.2, 12.2),
            ],
            gallery()?,
            HEIGHT,
        ),
        region(
            vec![(8.6, 10.0), (14.0, 10.0), (14.0, 12.2), (8.6, 12.2)],
            gallery()?,
            HEIGHT,
        ),
        region(
            vec![(14.0, 4.0), (16.2, 4.0), (16.2, 10.0), (14.0, 10.0)],
            gallery()?,
            HEIGHT,
        ),
        region(
            vec![(14.0, 12.2), (16.2, 12.2), (16.2, 18.0), (14.0, 18.0)],
            gallery()?,
            HEIGHT,
        ),
        region(
            vec![(21.0, 12.2), (22.0, 12.2), (22.0, 12.6), (21.0, 12.6)],
            passage()?,
            1.9,
        ),
        region(
            vec![
                (20.3, 12.6),
                (21.0, 12.6),
                (22.0, 12.6),
                (22.7, 12.6),
                (22.7, 15.0),
                (20.3, 15.0),
            ],
            cubiculum()?,
            2.5,
        ),
        region(
            vec![(26.0, 9.6), (27.0, 9.6), (27.0, 10.0), (26.0, 10.0)],
            passage()?,
            1.9,
        ),
        region(
            vec![
                (25.3, 7.2),
                (27.7, 7.2),
                (27.7, 9.6),
                (27.0, 9.6),
                (26.0, 9.6),
                (25.3, 9.6),
            ],
            cubiculum()?,
            2.5,
        ),
        region(
            vec![(4.6, 10.0), (8.6, 10.0), (8.6, 12.2), (4.6, 12.2)],
            [
                surface("stairwell floor", &[part(m::SANDSTONE, 1.0, 0.0)])?,
                surface("stairwell roof", &[part(m::SANDSTONE, 1.0, 0.3)])?,
                surface(
                    "stairwell walls",
                    &[
                        part(m::SANDSTONE, 0.96, 0.3),
                        part(m::WOOD_LINING, 0.04, 0.0),
                    ],
                )?,
            ],
            4.1,
        ),
    ];
    // Rock-cut steps up the stairwell to a landing 2 m up at the door to the surface.
    let steps = Prism {
        section: stair(4.66, (8.48, 0.28), (10, 0.2)),
        y: (10.05, 12.15),
        material: surface("steps", &[part(m::SANDSTONE, 1.0, 0.1)])?,
    };
    Ok(Space {
        non_diffuse: true,
        ..space(
            Room::stepped_regions(&regions)?.with_solids(&[steps])?,
            (
                sources(v(15.1, 11.1, 1.5), v(15.1, 10.5, 1.5), v(15.1, 11.7, 1.5)),
                positions(v(20.0, 10.9, 1.5), v(30.5, 11.4, 1.5)),
            ),
            3.5,
            "empty",
            reported(
                Decay::T30,
                mid((1.0, 2.0)),
                "estimate: no published measurement (survey row 25)",
            ),
            vec![
                "four galleries 2.2 m wide and 2.3 m high off a crossing; the sources at the crossing, the receivers down one gallery, which sees them",
                "two cubicula, 2.4 m square and 2.5 m high, off the long gallery through doorways 1 m wide with 1.9 m heads in its 0.4 m rock walls",
                "a stairwell 4.1 m high at the west gallery's end, with rock-cut steps as a solid up to a landing at the door to the surface (the wood lining row, 4 % of its walls)",
                "burial niches by characteristic depth (0.5 m), arcosolia in the cubicula 0.4 m",
                "long galleries keep their flutter discrete, so the scene is non-diffuse",
            ],
        )
    })
}

/// The gap a solid keeps from the faces it stands near or hangs under, m. **Chosen:** a few
/// centimetres, under a cell of the wave solver's grid in every room here.
const GAP: f64 = 0.04;

/// A floor-plan region under its own ceiling plane `z = h0 + ax·x + ay·y`, for [`sloped_regions`].
struct Sloped {
    plan: Vec<(f64, f64)>,
    plane: (f64, f64, f64),
    materials: [Material; 3],
}

fn plane_at((h0, ax, ay): (f64, f64, f64), (x, y): (f64, f64)) -> f64 {
    h0 + ax * x + ay * y
}

/// [`Room::stepped_regions`] with each region under its own ceiling plane: a splayed chamber under
/// its sloping ceiling and a door recess under its flat head. Regions meet vertex to vertex; a
/// shared edge is open up to the lower ceiling there, and the higher region keeps its wall above,
/// with a vertex at every other ceiling's height on each vertical edge, so no edge ends in a
/// T-junction. Two ceilings may not cross over a shared edge.
fn sloped_regions(regions: &[Sloped]) -> Result<Room, Error> {
    let key = |p: (f64, f64)| ((p.0 * 1e9).round() as i64, (p.1 * 1e9).round() as i64);
    let mut edges = HashMap::new();
    let mut heights_at: HashMap<(i64, i64), Vec<f64>> = HashMap::new();
    for (r, region) in regions.iter().enumerate() {
        let plan = &region.plan;
        for i in 0..plan.len() {
            edges.insert((key(plan[i]), key(plan[(i + 1) % plan.len()])), r);
            heights_at
                .entry(key(plan[i]))
                .or_default()
                .push(plane_at(region.plane, plan[i]));
        }
    }
    let cuts = |p: (f64, f64), lo: f64, hi: f64| {
        let mut c: Vec<f64> = heights_at[&key(p)]
            .iter()
            .copied()
            .filter(|&h| h > lo + 1e-9 && h < hi - 1e-9)
            .collect();
        c.sort_by(f64::total_cmp);
        c.dedup();
        c
    };
    let mut faces = Vec::new();
    let mut materials = Vec::new();
    for (r, region) in regions.iter().enumerate() {
        let (plan, base) = (&region.plan, 3 * r);
        let top = |p: (f64, f64)| plane_at(region.plane, p);
        materials.extend(region.materials.iter().cloned());
        faces.push((plan.iter().map(|&(x, y)| v(x, y, 0.0)).collect(), base));
        faces.push((
            plan.iter()
                .rev()
                .map(|&(x, y)| v(x, y, top((x, y))))
                .collect(),
            base + 1,
        ));
        for i in 0..plan.len() {
            let (a, b) = (plan[i], plan[(i + 1) % plan.len()]);
            let (lo_a, lo_b) = match edges.get(&(key(b), key(a))) {
                Some(&o) => {
                    let other = |p| plane_at(regions[o].plane, p);
                    if other(a) >= top(a) && other(b) >= top(b) {
                        continue;
                    }
                    if other(a) > top(a) || other(b) > top(b) {
                        return Err(Error::InvalidGeometry(format!(
                            "regions {r} and {o} have ceilings crossing over a shared edge"
                        )));
                    }
                    (other(a), other(b))
                }
                None => (0.0, 0.0),
            };
            let (hi_a, hi_b) = (top(a), top(b));
            let mut wall = vec![v(a.0, a.1, lo_a)];
            wall.extend(cuts(a, lo_a, hi_a).into_iter().map(|h| v(a.0, a.1, h)));
            wall.push(v(a.0, a.1, hi_a));
            wall.push(v(b.0, b.1, hi_b));
            wall.extend(
                cuts(b, lo_b, hi_b)
                    .into_iter()
                    .rev()
                    .map(|h| v(b.0, b.1, h)),
            );
            wall.push(v(b.0, b.1, lo_b));
            faces.push((wall, base + 2));
        }
    }
    Room::new(faces, materials)
}

/// A plan point, x and y in metres.
type Point = (f64, f64);

/// A door recess `depth` deep behind the wall from `a` to `b` (in its plan's counter-clockwise
/// order), between `along.0` and `along.1` m from `a`: the two points it opens at, in order from
/// `a`, to go into the room's plan, and the recess's own plan, counter-clockwise.
fn door_recess(a: Point, b: Point, along: (f64, f64), depth: f64) -> ([Point; 2], Vec<Point>) {
    let length = (b.0 - a.0).hypot(b.1 - a.1);
    let (ux, uy) = ((b.0 - a.0) / length, (b.1 - a.1) / length);
    // Outward, to the right of a → b.
    let (nx, ny) = (uy, -ux);
    let at = |s: f64| (a.0 + ux * s, a.1 + uy * s);
    let out = |p: (f64, f64)| (p.0 + nx * depth, p.1 + ny * depth);
    let (p0, p1) = (at(along.0), at(along.1));
    ([p0, p1], vec![p1, p0, out(p0), out(p1)])
}

/// A door recess's `[floor, head, walls]`: the door (the wood lining row stands for a chamber's
/// heavy door) over 60 % of its walls, a leaf 0.8–0.9 m wide between reveals 0.25–0.3 m deep, and
/// the chamber's `finish` over the reveals.
fn doorway(finish: m::Row) -> Result<[Material; 3], Error> {
    Ok([
        surface("recess floor", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?,
        surface("door head", &[part(finish, 1.0, 0.0)])?,
        surface(
            "door and reveals",
            &[part(m::WOOD_LINING, 0.6, 0.0), part(finish, 0.4, 0.0)],
        )?,
    ])
}

/// A loudspeaker cabinet: panels over a box of air, as the studios' amplifier cabinets.
fn cabinet() -> Result<Material, Error> {
    surface(
        "loudspeaker cabinet",
        &[part(m::WOOD_LINING, 0.6, 0.0), part(m::HARD, 0.4, 0.0)],
    )
}

/// A solid standing upright: a plan polygon, counter-clockwise seen from above, between the
/// heights `z`. A round column, a drain pipe, a loudspeaker cabinet turned in plan: what a
/// [`Prism`], swept along y, cannot be.
struct Upright {
    plan: Vec<(f64, f64)>,
    z: (f64, f64),
    material: Material,
}

/// A regular polygon of `sides` and circumradius `radius` about `centre`, counter-clockwise.
fn ring(centre: (f64, f64), radius: f64, sides: usize) -> Vec<(f64, f64)> {
    (0..sides)
        .map(|k| {
            let a = 2.0 * PI * k as f64 / sides as f64;
            (centre.0 + radius * a.cos(), centre.1 + radius * a.sin())
        })
        .collect()
}

/// The lowest point of a ceiling `plane` over the corners of `plan`.
fn under_plane(plane: (f64, f64, f64), plan: &[(f64, f64)]) -> f64 {
    plan.iter()
        .map(|&p| plane_at(plane, p))
        .fold(f64::INFINITY, f64::min)
}

/// A loudspeaker cabinet `(width, depth, height)` facing along `facing` in plan, its front 0.12 m
/// behind the `source` and its middle at the source's height; the stand is left out.
fn loudspeaker(
    source: Vec3,
    facing: (f64, f64),
    (width, depth, height): (f64, f64, f64),
    material: &Material,
) -> Upright {
    let length = facing.0.hypot(facing.1);
    let (fx, fy) = (facing.0 / length, facing.1 / length);
    let back = 0.12 + 0.5 * depth;
    let (cx, cy) = (source.x - fx * back, source.y - fy * back);
    let (a, b) = (0.5 * depth, 0.5 * width);
    Upright {
        // Counter-clockwise in the cabinet's own frame (facing, then to its left).
        plan: [(-a, -b), (a, -b), (a, b), (-a, b)]
            .into_iter()
            .map(|(s, t)| (cx + fx * s - fy * t, cy + fy * s + fx * t))
            .collect(),
        z: (source.z - 0.5 * height, source.z + 0.5 * height),
        material: material.clone(),
    }
}

/// A flight of `steps` steps `(count, rise)` rising toward −x from its foot at `foot.0` to a
/// landing that runs on to `landing_x`, each tread `foot.1` deep: a section in (x, z) for a
/// [`Prism`], [`GAP`] clear of the floor.
fn stair(landing_x: f64, foot: (f64, f64), (count, rise): (usize, f64)) -> Vec<(f64, f64)> {
    let (x0, tread) = foot;
    let mut section = vec![(landing_x, GAP), (x0, GAP)];
    for k in 1..=count {
        let x = x0 - tread * (k - 1) as f64;
        section.push((x, rise * k as f64));
        if k < count {
            section.push((x - tread, rise * k as f64));
        }
    }
    section.push((landing_x, rise * count as f64));
    section
}

/// `room` holding `uprights` and then the `solids` of [`Room::with_solids`]. An upright floats as
/// a solid does: its corners and the middles of its edges and ends lie inside, at least 1 cm from
/// every face, and its bounding box touches no other solid's.
fn furnish(room: Room, uprights: &[Upright], solids: &[Prism]) -> Result<Room, Error> {
    let span = |values: &mut dyn Iterator<Item = f64>| {
        values.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        })
    };
    let upright_box = |u: &Upright| {
        [
            span(&mut u.plan.iter().map(|p| p.0)),
            span(&mut u.plan.iter().map(|p| p.1)),
            u.z,
        ]
    };
    let prism_box = |p: &Prism| {
        [
            span(&mut p.section.iter().map(|q| q.0)),
            p.y,
            span(&mut p.section.iter().map(|q| q.1)),
        ]
    };
    let apart = |a: &[(f64, f64); 3], b: &[(f64, f64); 3]| {
        (0..3).any(|k| a[k].1 < b[k].0 || b[k].1 < a[k].0)
    };
    let boxes: Vec<_> = uprights.iter().map(upright_box).collect();
    let others: Vec<_> = solids.iter().map(prism_box).collect();
    for (i, a) in boxes.iter().enumerate() {
        if let Some(j) = boxes[i + 1..].iter().position(|b| !apart(a, b)) {
            return Err(Error::InvalidGeometry(format!(
                "uprights {i} and {} touch or overlap",
                i + 1 + j
            )));
        }
        if let Some(j) = others.iter().position(|b| !apart(a, b)) {
            return Err(Error::InvalidGeometry(format!(
                "upright {i} and solid {j} touch or overlap"
            )));
        }
    }
    let mut faces: Vec<(Vec<Vec3>, usize)> = Vec::new();
    let mut materials = room.materials.clone();
    for (index, u) in uprights.iter().enumerate() {
        let n = u.plan.len();
        let (z0, z1) = u.z;
        let (cx, cy) = (
            u.plan.iter().map(|p| p.0).sum::<f64>() / n as f64,
            u.plan.iter().map(|p| p.1).sum::<f64>() / n as f64,
        );
        let mut probes = vec![v(cx, cy, z0), v(cx, cy, z1), v(cx, cy, 0.5 * (z0 + z1))];
        for i in 0..n {
            let (a, b) = (u.plan[i], u.plan[(i + 1) % n]);
            let mid = (0.5 * (a.0 + b.0), 0.5 * (a.1 + b.1));
            for z in [z0, z1] {
                probes.push(v(a.0, a.1, z));
                probes.push(v(mid.0, mid.1, z));
            }
        }
        if probes
            .iter()
            .any(|&p| !room.contains(p) || room.clearance(p) < 0.01)
        {
            return Err(Error::InvalidGeometry(format!(
                "upright {index} must float clear inside the room, touching no face"
            )));
        }
        let material = materials.len();
        materials.push(u.material.clone());
        faces.push((
            u.plan.iter().rev().map(|&(x, y)| v(x, y, z0)).collect(),
            material,
        ));
        faces.push((u.plan.iter().map(|&(x, y)| v(x, y, z1)).collect(), material));
        for i in 0..n {
            let (a, b) = (u.plan[i], u.plan[(i + 1) % n]);
            faces.push((
                vec![
                    v(a.0, a.1, z0),
                    v(b.0, b.1, z0),
                    v(b.0, b.1, z1),
                    v(a.0, a.1, z1),
                ],
                material,
            ));
        }
    }
    let mut all: Vec<(Vec<Vec3>, usize)> = room
        .polygons
        .into_iter()
        .map(|p| (p.vertices, p.material))
        .collect();
    all.extend(faces);
    Room::new(all, materials)?.with_solids(solids)
}

/// `vertices` turned, if need be, so that the face's normal has the sign `up` in z.
fn facing_z(mut vertices: Vec<Vec3>, up: bool) -> Vec<Vec3> {
    let n = vertices.len();
    let twice_area: f64 = (0..n)
        .map(|i| {
            let (a, b) = (vertices[i], vertices[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    if (twice_area > 0.0) != up {
        vertices.reverse();
    }
    vertices
}

/// A hall of `bays.0` by `bays.1` bays, each `bay` (x, y) m, under groin vaults springing at
/// `spring` and rising `rise` to their crowns. Each vault is the union of two barrels across the
/// bay, so its groins run along the bay's diagonals in plan; each barrel's arch is an octagon's
/// half, two planar strips a side, the same at every bay's edge, so neighbouring bays and the
/// walls' lunettes meet vertex to vertex. Materials `[floor, walls, vaults]`.
fn groin_vaulted(
    bays: (usize, usize),
    bay: (f64, f64),
    (spring, rise): (f64, f64),
    materials: [Material; 3],
) -> Result<Room, Error> {
    // The arch's nodes across a bay, 0 to 1, and their heights over the springing, as fractions
    // of the rise: an octagon's half.
    let t1 = 0.5 * (1.0 - (0.25 * PI).cos());
    let nodes = [0.0, t1, 0.5, 1.0 - t1, 1.0];
    let h1 = (0.25 * PI).sin();
    let arch = [0.0, h1, 1.0, h1, 0.0].map(|h| spring + rise * h);
    let (lx, ly) = (bay.0 * bays.0 as f64, bay.1 * bays.1 as f64);
    let mut faces = vec![(
        vec![
            v(0.0, 0.0, 0.0),
            v(lx, 0.0, 0.0),
            v(lx, ly, 0.0),
            v(0.0, ly, 0.0),
        ],
        0,
    )];
    // The walls, each up to the springing and on through its bays' arches.
    let profile = |count: usize, width: f64| -> Vec<(f64, f64)> {
        let mut out = vec![(0.0, spring)];
        for i in 0..count {
            for k in 1..nodes.len() {
                out.push((width * (i as f64 + nodes[k]), arch[k]));
            }
        }
        out
    };
    let along_x = profile(bays.0, bay.0);
    let along_y = profile(bays.1, bay.1);
    let mut wall = |foot: [Vec3; 2], top: Vec<Vec3>| {
        let mut vertices = foot.to_vec();
        vertices.extend(top);
        faces.push((vertices, 1));
    };
    wall(
        [v(lx, 0.0, 0.0), v(0.0, 0.0, 0.0)],
        along_x.iter().map(|&(x, z)| v(x, 0.0, z)).collect(),
    );
    wall(
        [v(0.0, ly, 0.0), v(lx, ly, 0.0)],
        along_x.iter().rev().map(|&(x, z)| v(x, ly, z)).collect(),
    );
    wall(
        [v(0.0, 0.0, 0.0), v(0.0, ly, 0.0)],
        along_y.iter().rev().map(|&(y, z)| v(0.0, y, z)).collect(),
    );
    wall(
        [v(lx, ly, 0.0), v(lx, 0.0, 0.0)],
        along_y.iter().map(|&(y, z)| v(lx, y, z)).collect(),
    );
    // Each bay's four webs, in normalized (w, u) across x and y: the webs on the bay's y edges
    // are strips of the barrel arched across x, those on its x edges of the barrel across y.
    for i in 0..bays.0 {
        for j in 0..bays.1 {
            let at =
                |(w, u): (f64, f64), z: f64| v(bay.0 * (i as f64 + w), bay.1 * (j as f64 + u), z);
            for k in 0..nodes.len() - 1 {
                let (a, b) = (nodes[k], nodes[k + 1]);
                // How far each strip's ends reach in from the bay's edge: to the diagonals.
                let (ra, rb) = (a.min(1.0 - a), b.min(1.0 - b));
                let webs: [[(f64, f64); 4]; 4] = [
                    [(a, 0.0), (b, 0.0), (b, rb), (a, ra)],
                    [(a, 1.0), (b, 1.0), (b, 1.0 - rb), (a, 1.0 - ra)],
                    [(0.0, a), (0.0, b), (rb, b), (ra, a)],
                    [(1.0, a), (1.0, b), (1.0 - rb, b), (1.0 - ra, a)],
                ];
                // A strip's height follows its own parameter, so it is level along the strip.
                let heights = [arch[k], arch[k + 1], arch[k + 1], arch[k]];
                for corners in &webs {
                    let mut vertices: Vec<Vec3> = Vec::new();
                    for (&q, &z) in corners.iter().zip(&heights) {
                        let p = at(q, z);
                        if vertices
                            .last()
                            .is_none_or(|last| (*last - p).length() > 1e-9)
                        {
                            vertices.push(p);
                        }
                    }
                    if (vertices[0] - *vertices.last().expect("vertices")).length() <= 1e-9 {
                        vertices.pop();
                    }
                    faces.push((facing_z(vertices, false), 2));
                }
            }
        }
    }
    Room::new(faces, materials.into())
}

/// A concrete silo: a regular polygon of `sides` and circumradius `radius` centred at
/// (`radius`, `radius`). A sloped fill runs down from `fill` m at the wall to a flat floor of
/// circumradius `flat`; the walls rise from the fill to `eaves`, under a cone rising `rise` to its
/// apex. Materials `[floor, walls, roof]`.
fn silo(
    (radius, sides): (f64, usize),
    (flat, fill): (f64, f64),
    (eaves, rise): (f64, f64),
    materials: [Material; 3],
) -> Result<Room, Error> {
    let at = |r: f64, k: usize, z: f64| {
        let a = 2.0 * PI * (k % sides) as f64 / sides as f64;
        v(radius + r * a.cos(), radius + r * a.sin(), z)
    };
    let mut faces = vec![((0..sides).map(|k| at(flat, k, 0.0)).collect(), 0)];
    let apex = v(radius, radius, eaves + rise);
    for k in 0..sides {
        faces.push((
            facing_z(
                vec![
                    at(flat, k, 0.0),
                    at(flat, k + 1, 0.0),
                    at(radius, k + 1, fill),
                    at(radius, k, fill),
                ],
                true,
            ),
            0,
        ));
        faces.push((
            vec![
                at(radius, k, fill),
                at(radius, k, eaves),
                at(radius, k + 1, eaves),
                at(radius, k + 1, fill),
            ],
            1,
        ));
        faces.push((
            facing_z(
                vec![at(radius, k, eaves), at(radius, k + 1, eaves), apex],
                false,
            ),
            2,
        ));
    }
    Room::new(faces, materials.into())
}

/// A cave: a floor `plan`, counter-clockwise seen from above, walled up to `tops`, one height per
/// corner, under a roof of planar triangles. Each wall's roof facet runs from its top edge to the
/// apex `side[i]` of the two; where the walls change apex, a facet joins the two apexes, so the
/// ridge between them closes the roof. Materials `[floor, roof, walls]`.
fn domed_cave(
    plan: &[(f64, f64)],
    tops: &[f64],
    apexes: [(f64, f64, f64); 2],
    side: &[usize],
    materials: [Material; 3],
) -> Result<Room, Error> {
    let n = plan.len();
    let top = |i: usize| v(plan[i % n].0, plan[i % n].1, tops[i % n]);
    let apex = |s: usize| v(apexes[s].0, apexes[s].1, apexes[s].2);
    let mut faces = vec![(plan.iter().map(|&(x, y)| v(x, y, 0.0)).collect(), 0)];
    for i in 0..n {
        let (a, b) = (plan[i], plan[(i + 1) % n]);
        faces.push((
            vec![v(a.0, a.1, 0.0), top(i), top(i + 1), v(b.0, b.1, 0.0)],
            2,
        ));
        faces.push((facing_z(vec![top(i), top(i + 1), apex(side[i])], false), 1));
        let next = side[(i + 1) % n];
        if next != side[i] {
            faces.push((
                facing_z(vec![top(i + 1), apex(side[i]), apex(next)], false),
                1,
            ));
        }
    }
    Room::new(faces, materials.into())
}
