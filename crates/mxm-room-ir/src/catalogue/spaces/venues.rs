use super::*;

/// The share of a block's faces that is its top, `x`, `y` and `z` its extents: a seating row's
/// share on a seating solid, since the row is measured per area of seating seen from above.
fn top_share(x: f64, y: f64, z: f64) -> f64 {
    x * y / (2.0 * (x * y + x * z + y * z))
}

/// A bank of `rows` steps facing −x, each `tread` deep and `rise` high, its front riser at `x0`
/// rising from `z0`, the stepped section closed down to `z0` and swept along `y`: tiered seating
/// or a telescopic stand, one prism per bank. With `z0 = 0` it stands on the floor of a
/// [`Room::box_with_prisms`]. Returns the prism and its seating share: the treads' area (the bank
/// seen from above) over all its faces, less the floor edge when it stands.
fn bank_facing_minus_x(
    (x0, z0): (f64, f64),
    (rows, tread, rise): (usize, f64, f64),
    y: (f64, f64),
    material: &Material,
) -> (Prism, f64) {
    let mut section = vec![(x0 + rows as f64 * tread, z0), (x0, z0)];
    for i in 0..rows {
        let (xa, za) = (x0 + i as f64 * tread, z0 + (i + 1) as f64 * rise);
        section.push((xa, za));
        section.push((xa + tread, za));
    }
    let depth = rows as f64 * tread;
    let length = y.1 - y.0;
    let area: f64 = (0..rows).map(|i| tread * (i + 1) as f64 * rise).sum();
    let height = rows as f64 * rise;
    // Treads and risers, the back, and the floor edge unless it stands.
    let edges = depth + height + height + if z0 > 0.0 { depth } else { 0.0 };
    let share = depth * length / (edges * length + 2.0 * area);
    (
        Prism {
            section,
            y,
            material: material.clone(),
        },
        share,
    )
}

pub fn club_venue() -> Result<Space, Error> {
    let size = v(32.3, 11.6, 8.0);
    // The long walls are treated as a rock venue is: broadband panels, membrane bass absorbers in
    // the lower wall, painted block between, fire doors. The stage end is draped, the rear wall
    // behind the balcony absorbent.
    let long_walls = surface(
        "long walls",
        &[
            part(m::GLASS_WOOL, 0.30, 0.05),
            part(m::BASS_TRAP, 0.25, 0.1),
            relief(m::BLOCK_PAINTED, 0.35, 0.3),
            part(m::WOOD_LINING, 0.10, 0.0),
        ],
    )?;
    let stage_wall = surface(
        "stage wall",
        &[
            part(m::VELOUR, 0.55, 0.15),
            part(m::BASS_TRAP, 0.20, 0.1),
            part(m::BLOCK_PAINTED, 0.25, 0.0),
        ],
    )?;
    let rear_wall = surface(
        "rear wall",
        &[
            part(m::GLASS_WOOL, 0.45, 0.05),
            part(m::BASS_TRAP, 0.20, 0.1),
            part(m::BLOCK_PAINTED, 0.25, 0.0),
            part(m::WOOD_LINING, 0.10, 0.0),
        ],
    )?;
    // The stage and the bar are solids now, so the floor is concrete alone.
    let floor = surface("floor", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?;
    let ceiling = surface(
        "roof deck",
        &[
            part(m::GLASS_WOOL, 0.45, 0.0),
            part(m::BASS_TRAP, 0.15, 0.1),
            relief(m::HARD, 0.40, 0.5),
        ],
    )?;
    let stage = surface(
        "stage",
        &[part(m::WOOD_FLOOR, 0.75, 0.0), part(m::VELOUR, 0.25, 0.1)],
    )?;
    let backline = surface(
        "PA stacks and backline",
        &[part(m::WOOD_LINING, 0.6, 0.0), part(m::HARD, 0.4, 0.05)],
    )?;
    let riser = surface("drum riser", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let bar = surface("bar counter", &[part(m::WOOD_LINING, 1.0, 0.05)])?;
    let back_bar = surface(
        "back bar",
        &[part(m::HARD, 0.6, 0.3), part(m::GLASS, 0.4, 0.0)],
    )?;
    let balcony = surface(
        "balcony",
        &[part(m::HARD, 0.6, 0.0), part(m::WOOD_FLOOR, 0.4, 0.0)],
    )?;
    let steel = surface("trusses, columns and ducts", &[part(m::HARD, 1.0, 0.0)])?;
    let foh = surface(
        "mixing position",
        &[part(m::WOOD_LINING, 0.7, 0.0), part(m::HARD, 0.3, 0.1)],
    )?;
    // Standing on the floor: the stage across the near end, a bar counter and the back bar behind
    // it along the y = 0 wall.
    let standing = [
        block((0.1, 4.8), (0.9, 10.7), (0.0, 1.0), &stage),
        block((18.5, 26.5), (1.5, 2.2), (0.0, 1.1), &bar),
        block((18.5, 26.5), (0.1, 0.6), (0.0, 2.2), &back_bar),
    ];
    let mut floating = vec![
        // On the stage: a PA stack at each front corner, a drum riser, guitar and bass amplifiers.
        block((3.15, 4.15), (1.2, 2.4), (1.03, 3.2), &backline),
        block((3.15, 4.15), (9.2, 10.4), (1.03, 3.2), &backline),
        block((0.5, 2.0), (4.6, 7.0), (1.03, 1.45), &riser),
        block((0.9, 1.6), (2.8, 3.6), (1.03, 2.3), &backline),
        block((0.9, 1.6), (8.0, 8.8), (1.03, 2.0), &backline),
        // A lighting truss over the stage front.
        block((3.6, 4.0), (1.0, 10.6), (5.6, 6.0), &steel),
        // The mixing position on its riser two thirds of the way back.
        block((20.0, 22.4), (4.5, 7.1), (0.03, 0.3), &foh),
        block((20.3, 21.3), (4.8, 6.8), (0.4, 1.15), &foh),
        // A balcony across the rear, its parapet, and two columns under its front.
        block((27.5, 32.25), (0.05, 11.55), (3.3, 3.6), &balcony),
        block((27.5, 27.65), (0.05, 11.55), (3.65, 4.7), &balcony),
        block((27.7, 28.0), (3.6, 3.9), (0.03, 3.25), &steel),
        block((27.7, 28.0), (7.7, 8.0), (0.03, 3.25), &steel),
        // A supply duct along the y = 11.6 wall under the roof.
        block((5.0, 31.0), (10.2, 11.0), (6.3, 6.9), &steel),
    ];
    // Roof trusses across the room, as beams.
    floating.extend(row_of_blocks(
        6,
        Axis::X,
        (5.5, 30.5),
        0.3,
        (0.3, 11.3),
        (7.1, 7.8),
        &steel,
    ));
    let faces = [
        stage_wall,
        rear_wall,
        long_walls.clone(),
        long_walls,
        floor,
        ceiling,
    ];
    let room =
        Room::box_with_prisms(v(0.0, 0.0, 0.0), size, faces, &standing)?.with_solids(&floating)?;
    Ok(Space {
        room,
        air: Air::standard(),
        // The band on the stage, 0.8 m above its deck; the left and right sources in front of the
        // PA stacks at the stage's front corners.
        sources: sources(v(2.5, 5.8, 1.8), v(4.35, 1.8, 2.5), v(4.35, 9.8, 2.5)),
        positions: positions(v(10.0, 5.2, 1.6), v(26.0, 6.8, 1.6)),
        non_diffuse: false,
        seam_hz: None,
        max_time_s: 3.0,
        occupancy: "unoccupied standing floor",
        reference: gated(
            Decay::T30,
            Target::Mean {
                first: 1,
                last: 4,
                range: (0.6, 1.6),
            },
            "Adelman-Larsen 2010 Table I: 20 rock venues, T30 mean over 250 Hz–2 kHz",
        ),
        notes: vec![
            "the research notes' rectangular hall, 32.3 × 11.6 × 8 m",
            "a 1 m stage across the near end with a PA stack at each front corner, a drum riser and two amplifiers; a draped wall behind it",
            "a bar counter and back bar along one long wall, a mixing position on its riser, a balcony across the rear with its parapet and two columns, a lighting truss, six roof trusses and a duct, as solids",
            "the long walls broadband panels and membrane bass absorbers (the bass trap row) over painted block, as treated rock venues are; the floor concrete alone",
            "the left and right sources are in front of the PA stacks, the centre the band on the stage",
        ],
    })
}

pub fn indoor_arena() -> Result<Space, Error> {
    let floor = surface("arena floor", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?;
    let fascia = surface(
        "dasher boards, cross aisle and fascias",
        &[part(m::HARD, 0.8, 0.1), part(m::WOOD_LINING, 0.2, 0.0)],
    )?;
    let suites = surface(
        "suite fronts",
        &[part(m::GLASS, 0.6, 0.0), relief(m::HARD, 0.4, 0.5)],
    )?;
    let walls = surface(
        "concourse walls",
        &[
            relief(m::HARD, 0.3, 1.0),
            part(m::GLASS_WOOL, 0.3, 0.0),
            part(m::WOOD_LINING, 0.2, 0.0),
            part(m::GLASS, 0.2, 0.0),
        ],
    )?;
    // A treated arena's roof: a perforated deck with fleece behind it over half, solid deck panels
    // over insulation (the plywood membrane row stands in for them) over a fifth, the rest steel.
    let roof = surface(
        "roof",
        &[
            part(m::PERFORATED_METAL, 0.5, 0.0),
            part(m::BASS_TRAP, 0.2, 0.0),
            relief(m::HARD, 0.3, 1.0),
        ],
    )?;
    // A bowl of four stepped sides round a 40 × 50 m floor, every ring the floor's rectangle grown
    // by its distance d: a 1.2 m dasher wall, a lower bowl of 16 rows (0.85 m treads, 0.4 m rises),
    // a 2.4 m cross aisle, the suites' 4 m glass front, an upper bowl of 14 rows (0.8 m, 0.5 m) and
    // the concourse wall to the roof at 26 m. Each profile point carries the material of the
    // segment leaving it: 1 the seating, 2 the fascias, 3 the suites, 4 the concourse walls.
    const ROOF: f64 = 26.0;
    let (x0, y0, x1, y1) = (27.2, 27.2, 67.2, 77.2);
    let perimeter = |d: f64| 2.0 * (x1 - x0 + 2.0 * d) + 2.0 * (y1 - y0 + 2.0 * d);
    let (mut treads, mut risers) = (0.0, 0.0);
    let mut profile: Vec<(f64, f64, usize)> = vec![(0.0, 0.0, 2)];
    let mut z = 1.2;
    for (first, rows, tread, rise) in [(0.0, 16, 0.85, 0.4), (16.0, 14, 0.8, 0.5)] {
        for i in 0..rows {
            let d = first + tread * i as f64;
            profile.push((d, z, 1));
            treads += tread * 0.5 * (perimeter(d) + perimeter(d + tread));
            if first == 0.0 || i + 1 < rows {
                profile.push((d + tread, z, 1));
                risers += rise * perimeter(d + tread);
                z += rise;
            } else {
                profile.push((d + tread, z, 4));
            }
        }
        if first == 0.0 {
            // The cross aisle, then the suites' front.
            profile.push((13.6, z, 2));
            profile.push((16.0, z, 3));
            z += 4.0;
        }
    }
    profile.push((27.2, ROOF, 4));
    // The seats row is per area of seating seen from above, so it covers the treads' share of the
    // stepped seating's faces and the hard row the rest, one blend over treads and risers alike: a
    // riser stands behind the seat backs of the row below, which a ray crossing the bowl meets.
    let share = treads / (treads + risers);
    let seating = surface(
        "seating",
        &[part(m::SEATS, share, 0.45), part(m::HARD, 1.0 - share, 0.0)],
    )?;
    let ring = |d: f64| {
        [
            (x0 - d, y0 - d),
            (x1 + d, y0 - d),
            (x1 + d, y1 + d),
            (x0 - d, y1 + d),
        ]
    };
    let mut faces: Vec<(Vec<Vec3>, usize)> =
        vec![(ring(0.0).iter().map(|&(x, y)| v(x, y, 0.0)).collect(), 0)];
    for w in profile.windows(2) {
        let ((da, za, material), (db, zb, _)) = (w[0], w[1]);
        let (a, b) = (ring(da), ring(db));
        for i in 0..4 {
            let j = (i + 1) % 4;
            faces.push((
                vec![
                    v(a[i].0, a[i].1, za),
                    v(b[i].0, b[i].1, zb),
                    v(b[j].0, b[j].1, zb),
                    v(a[j].0, a[j].1, za),
                ],
                material,
            ));
        }
    }
    faces.push((
        ring(27.2)
            .iter()
            .rev()
            .map(|&(x, y)| v(x, y, ROOF))
            .collect(),
        5,
    ));
    let bowl = Room::new(faces, vec![floor, seating, fascia, suites, walls, roof])?;
    let stage = surface(
        "stage",
        &[part(m::WOOD_FLOOR, 0.6, 0.0), part(m::VELOUR, 0.4, 0.1)],
    )?;
    let steel = surface("rig, trusses and arrays", &[part(m::HARD, 1.0, 0.0)])?;
    let arrays = surface(
        "PA arrays",
        &[part(m::WOOD_LINING, 0.6, 0.0), part(m::HARD, 0.4, 0.05)],
    )?;
    let scoreboard = surface(
        "scoreboard",
        &[part(m::GLASS, 0.5, 0.0), part(m::HARD, 0.5, 0.1)],
    )?;
    let mut solids = vec![
        // An end stage 20 × 11.4 m and 1.8 m high at the y = 27.2 end, with two lighting trusses
        // over it and a line array hung at each front corner.
        block((37.2, 57.2), (27.6, 39.0), (0.03, 1.8), &stage),
        block((37.2, 57.2), (30.0, 30.5), (12.0, 12.5), &steel),
        block((37.2, 57.2), (36.0, 36.5), (12.0, 12.5), &steel),
        block((54.7, 55.7), (38.4, 39.5), (8.5, 14.5), &arrays),
        block((38.7, 39.7), (38.4, 39.5), (8.5, 14.5), &arrays),
        // The centre-hung scoreboard over the floor.
        block((41.2, 53.2), (46.2, 58.2), (15.0, 20.0), &scoreboard),
    ];
    // Seven long-span roof trusses across the short way, as beams 3 m deep.
    solids.extend(row_of_blocks(
        7,
        Axis::Y,
        (10.0, 94.4),
        0.6,
        (1.0, 93.4),
        (22.5, 25.5),
        &steel,
    ));
    Ok(Space {
        room: bowl.with_solids(&solids)?,
        air: Air::standard(),
        // The singer on the stage; the left and right sources in front of the hung arrays.
        sources: sources(v(47.2, 33.0, 3.4), v(55.2, 39.8, 12.0), v(39.2, 39.8, 12.0)),
        // The far listener seated in the third row of the upper bowl opposite the stage.
        positions: positions(v(48.4, 53.5, 1.6), v(62.0, 95.2, 13.8)),
        non_diffuse: false,
        seam_hz: None,
        max_time_s: 6.0,
        occupancy: "unoccupied seats",
        reference: reported(
            Decay::T30,
            Target::Mean {
                first: 0,
                last: 4,
                range: (1.3, 2.7),
            },
            "Eşmebaşı Table 1 (secondary): treated arenas, mean 125 Hz–2 kHz",
        ),
        notes: vec![
            "a bowl of four stepped sides round a 40 × 50 m floor: a dasher wall, a lower bowl of 16 rows, a cross aisle, the suites' glass front, an upper bowl of 14 rows, the concourse wall to a roof at 26 m",
            "the seats row over the treads' share of the stepped seating's faces (its area seen from above), the hard row over the rest, one blend on treads and risers: a riser stands behind the seat backs of the row below",
            "an end stage with two lighting trusses and a hung line array at each front corner, a centre-hung scoreboard and seven long-span roof trusses (3 m deep) as solids",
            "the roof a perforated deck over half and solid deck panels over insulation over a fifth, for which the plywood membrane row (bass trap) stands in",
            "the left and right sources are the hung arrays; the far listener sits in the upper bowl's third row opposite the stage",
        ],
    })
}

/// Adelman-Larsen 2010 Table I, the club class, for a venue outside its 655–6,500 m³.
fn rock_venues(basis: &'static str) -> Reference {
    reported(
        Decay::T30,
        Target::Mean {
            first: 1,
            last: 4,
            range: (0.6, 1.6),
        },
        basis,
    )
}

/// Blocks `size` (x, y) in plan and `z` high centred on every pair of `xs` and `ys`: tables with
/// their chairs, cafe groups, benches in a grid.
fn grid_of_blocks(
    xs: &[f64],
    ys: &[f64],
    size: (f64, f64),
    z: (f64, f64),
    material: &Material,
) -> Vec<Prism> {
    let (hx, hy) = (0.5 * size.0, 0.5 * size.1);
    xs.iter()
        .flat_map(|&x| ys.iter().map(move |&y| (x, y)))
        .map(|(x, y)| block((x - hx, x + hx), (y - hy, y + hy), z, material))
        .collect()
}

/// The share of a [`seat_facing_minus_x`] solid's faces that is its plan area: the seating row's
/// share on it.
fn seat_share(
    (front, back_face, rear): (f64, f64, f64),
    (under, cushion, top): (f64, f64, f64),
    length: f64,
) -> f64 {
    let (depth, back) = ((rear - front).abs(), (rear - back_face).abs());
    let perimeter =
        depth + (top - under) + back + (top - cushion) + (depth - back) + (cushion - under);
    let end = depth * (cushion - under) + back * (top - cushion);
    depth * length / (perimeter * length + 2.0 * end)
}

/// A seat facing +x, its back toward −x: [`seat_facing_minus_x`]'s section mirrored, `x` running
/// from the seat's front edge (the largest) through the back's front face to its rear.
fn seat_facing_plus_x(
    x: (f64, f64, f64),
    z: (f64, f64, f64),
    y: (f64, f64),
    material: &Material,
) -> Prism {
    seat_facing_minus_x(x, z, y, material)
}

pub fn jazz_club() -> Result<Space, Error> {
    // Exposed brick with some panelling and framed pictures; the bar is a solid now, so the hard
    // part that stood for it is gone.
    let walls = surface(
        "walls",
        &[
            part(m::BRICK, 0.70, 0.05),
            part(m::WOOD_LINING, 0.20, 0.1),
            part(m::GLASS, 0.10, 0.0),
        ],
    )?;
    let floor = surface("floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let ceiling = surface(
        "ceiling",
        &[
            part(m::PLASTERBOARD, 0.72, 0.0),
            part(m::GLASS_WOOL, 0.28, 0.0),
        ],
    )?;
    let bay = [
        surface("bar floor", &[part(m::TILE, 1.0, 0.0)])?,
        surface("bar soffit", &[part(m::PLASTERBOARD, 1.0, 0.0)])?,
        surface(
            "bar alcove walls",
            &[part(m::BRICK, 0.6, 0.05), part(m::GLASS, 0.4, 0.0)],
        )?,
    ];
    let recess = [
        surface("stage recess floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
        surface("stage recess ceiling", &[part(m::PLASTERBOARD, 1.0, 0.0)])?,
        surface(
            "stage curtain",
            &[part(m::VELOUR, 0.7, 0.15), part(m::BRICK, 0.3, 0.0)],
        )?,
    ];
    // The plan: a 14 × 9 m room, a bar in an alcove 1.6 m deep under a 2.7 m soffit off the y = 0
    // wall, and a shallow curtained recess behind the stage at the x = 0 end.
    let room = Room::stepped_regions(&[
        Region {
            plan: vec![
                (0.0, 0.0),
                (5.0, 0.0),
                (12.0, 0.0),
                (14.0, 0.0),
                (14.0, 9.0),
                (0.0, 9.0),
                (0.0, 7.5),
                (0.0, 1.5),
            ],
            materials: [floor, ceiling, walls],
            height: 3.2,
        },
        Region {
            plan: vec![(5.0, -1.6), (12.0, -1.6), (12.0, 0.0), (5.0, 0.0)],
            materials: bay,
            height: 2.7,
        },
        Region {
            plan: vec![(-0.5, 1.5), (0.0, 1.5), (0.0, 7.5), (-0.5, 7.5)],
            materials: recess,
            height: 3.2,
        },
    ])?;
    let riser = surface("stage riser", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let wood = surface(
        "piano, drums and amplifier",
        &[part(m::WOOD_LINING, 1.0, 0.0)],
    )?;
    let lid = surface("piano lid", &[part(m::PARQUET, 1.0, 0.0)])?;
    let bar = surface("bar counter", &[part(m::WOOD_LINING, 1.0, 0.05)])?;
    let back_bar = surface(
        "back bar",
        &[part(m::HARD, 0.5, 0.3), part(m::GLASS, 0.5, 0.0)],
    )?;
    let beam = surface("ceiling beams", &[part(m::PLASTER, 1.0, 0.0)])?;
    // A cafe table and its chairs as one block 1.2 m square and 0.72 m high: the wooden chairs row
    // over its top, the hard row over the rest.
    let group = (1.2, 1.2, 0.72);
    let share = top_share(group.0, group.1, group.2);
    let tables = surface(
        "tables and chairs",
        &[
            part(m::WOODEN_CHAIRS, share, 0.75),
            part(m::HARD, 1.0 - share, 0.0),
        ],
    )?;
    // A banquette along the far end facing the stage: the medium upholstered row over its plan
    // area, the hard row over the rest of its faces.
    let (x, z, length) = ((13.25, 13.75, 13.95), (0.03, 0.45, 1.0), 7.8);
    let share = seat_share(x, z, length);
    let banquette = surface(
        "banquette",
        &[
            part(m::MEDIUM_SEATS, share, 0.6),
            part(m::HARD, 1.0 - share, 0.0),
        ],
    )?;
    let mut solids = vec![
        // The stage riser, running into the curtained recess, with a baby grand (its lid on the
        // short stick), a kick drum lying along y and a bass amplifier on it.
        block((-0.45, 2.6), (1.55, 7.45), (0.02, 0.45), &riser),
        block((0.1, 1.6), (5.3, 6.8), (0.5, 0.98), &wood),
        Prism {
            section: vec![(1.55, 1.0), (0.15, 1.25), (0.15, 1.28), (1.55, 1.03)],
            y: (5.35, 6.75),
            material: lid,
        },
        cylinder_along_y((0.6, 0.76), 0.25, 10, (2.4, 2.8), &wood),
        block((0.1, 0.6), (3.4, 3.9), (0.5, 1.1), &wood),
        // The bar counter across the alcove's mouth and the back bar on its rear wall.
        block((5.3, 11.7), (-0.25, 0.4), (0.03, 1.1), &bar),
        block((5.2, 11.8), (-1.55, -1.15), (0.03, 2.2), &back_bar),
        // Two cased beams across under the ceiling.
        block((4.4, 4.7), (0.05, 8.95), (2.85, 3.15), &beam),
        block((9.4, 9.7), (0.05, 8.95), (2.85, 3.15), &beam),
        seat_facing_minus_x(x, z, (0.6, 0.6 + length), &banquette),
    ];
    // Twenty cafe tables with their chairs in four rows facing the stage.
    solids.extend(grid_of_blocks(
        &[4.3, 6.3, 8.3, 10.3, 12.3],
        &[2.3, 4.2, 6.1, 8.0],
        (group.0, group.1),
        (0.03, 0.03 + group.2),
        &tables,
    ));
    let (sources, [near, far]) = layout(v(14.0, 9.0, 3.2));
    Ok(space(
        room.with_solids(&solids)?,
        (
            sources,
            // The far listener seated at a table.
            positions(near.receiver, v(far.receiver.x, far.receiver.y, 1.2)),
        ),
        2.5,
        "unoccupied tables and chairs",
        rock_venues(
            "Adelman-Larsen 2010 Table I: 20 rock venues of 655–6,500 m³, T30 mean 250 Hz–2 kHz, a larger class",
        ),
        vec![
            "a low brick room 14 × 9 × 3.2 m: the bar in an alcove under a soffit off one long wall, the stage riser running into a shallow curtained recess at the near end",
            "on the stage a baby grand with its lid on the short stick, a kick drum and a bass amplifier; the bar counter and back bar, two cased ceiling beams, a banquette along the far end and twenty cafe tables with their chairs, as solids",
            "each table and its chairs is one block: the wooden chairs row over its top, the hard row over the rest; the banquette the medium upholstered row over its plan area, the hard row over the rest",
            "the far listener sits at a table",
        ],
    ))
}

pub fn brick_pub() -> Result<Space, Error> {
    // Brick above a panelled dado; the bar is a solid now and the windows are in the bays.
    let walls = surface(
        "walls",
        &[
            part(m::BRICK, 0.45, 0.0),
            part(m::WOOD_LINING, 0.35, 0.05),
            part(m::PLASTER, 0.10, 0.0),
            part(m::GLASS, 0.10, 0.0),
        ],
    )?;
    // Boards along the bar, carpet over the lounge half.
    let floor = surface(
        "floor",
        &[part(m::WOOD_FLOOR, 0.5, 0.0), part(m::CARPET, 0.5, 0.01)],
    )?;
    let ceiling = surface(
        "ceiling",
        &[part(m::PLASTER, 0.7, 0.0), part(m::WOOD_LINING, 0.3, 0.05)],
    )?;
    let bay = || -> Result<[Material; 3], Error> {
        Ok([
            surface("bay floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
            surface("bay ceiling", &[part(m::PLASTER, 1.0, 0.0)])?,
            surface(
                "bay windows",
                &[
                    part(m::GLASS, 0.55, 0.0),
                    part(m::WOOD_LINING, 0.25, 0.05),
                    part(m::CURTAIN, 0.20, 0.2),
                ],
            )?,
        ])
    };
    // The plan: 12 × 8 m, a chimney breast 0.45 m proud of the x = 0 wall, and two splayed bay
    // windows off the street wall at y = 8, their heads at 2.4 m so the wall above them stays.
    let room = Room::stepped_regions(&[
        Region {
            plan: vec![
                (0.0, 0.0),
                (12.0, 0.0),
                (12.0, 8.0),
                (10.0, 8.0),
                (7.6, 8.0),
                (4.4, 8.0),
                (2.0, 8.0),
                (0.0, 8.0),
                (0.0, 4.9),
                (0.45, 4.9),
                (0.45, 3.1),
                (0.0, 3.1),
            ],
            materials: [floor, ceiling, walls],
            height: 3.0,
        },
        Region {
            plan: vec![(2.0, 8.0), (4.4, 8.0), (3.9, 8.6), (2.5, 8.6)],
            materials: bay()?,
            height: 2.4,
        },
        Region {
            plan: vec![(7.6, 8.0), (10.0, 8.0), (9.5, 8.6), (8.1, 8.6)],
            materials: bay()?,
            height: 2.4,
        },
    ])?;
    let bar = surface("bar counter", &[part(m::WOOD_LINING, 1.0, 0.05)])?;
    let back_bar = surface(
        "back bar",
        &[part(m::HARD, 0.5, 0.3), part(m::GLASS, 0.5, 0.0)],
    )?;
    // Solid oak beams: the parquet row, solid wood on no air gap, is the nearest.
    let beam = surface("ceiling beams", &[part(m::PARQUET, 1.0, 0.0)])?;
    let (x, z, length) = ((11.4, 11.8, 11.95), (0.03, 0.45, 1.25), 5.4);
    let share = seat_share(x, z, length);
    let settle = surface(
        "settle",
        &[
            part(m::MEDIUM_SEATS, share, 0.6),
            part(m::HARD, 1.0 - share, 0.0),
        ],
    )?;
    let (banquette_x, banquette_z) = ((0.6, 0.15, 0.05), (0.03, 0.45, 0.95));
    let share = seat_share(banquette_x, banquette_z, 2.6);
    let banquette = surface(
        "banquettes",
        &[
            part(m::MEDIUM_SEATS, share, 0.6),
            part(m::HARD, 1.0 - share, 0.0),
        ],
    )?;
    let group = (1.1, 1.1, 0.72);
    let share = top_share(group.0, group.1, group.2);
    let tables = surface(
        "tables and stools",
        &[
            part(m::WOODEN_CHAIRS, share, 0.75),
            part(m::HARD, 1.0 - share, 0.0),
        ],
    )?;
    let mut solids = vec![
        // The bar counter along the y = 0 wall and the back bar behind it.
        block((3.0, 9.5), (1.35, 2.0), (0.03, 1.1), &bar),
        block((3.0, 9.5), (0.05, 0.6), (0.03, 2.3), &back_bar),
        // A high-backed settle along the x = 12 end, facing the room, and upholstered banquettes
        // either side of the chimney breast.
        seat_facing_minus_x(x, z, (2.2, 2.2 + length), &settle),
        seat_facing_plus_x(banquette_x, banquette_z, (0.3, 2.9), &banquette),
        seat_facing_plus_x(banquette_x, banquette_z, (5.1, 7.7), &banquette),
    ];
    // Three oak beams across under the ceiling.
    solids.extend(row_of_blocks(
        3,
        Axis::X,
        (2.9, 9.35),
        0.25,
        (0.05, 7.95),
        (2.7, 2.95),
        &beam,
    ));
    // Tables with their stools: three in front of the settle and four in the room.
    let small = (1.1, 0.9);
    let share_small = top_share(small.0, small.1, 0.72);
    let by_settle = surface(
        "tables and stools by the settle",
        &[
            part(m::WOODEN_CHAIRS, share_small, 0.75),
            part(m::HARD, 1.0 - share_small, 0.0),
        ],
    )?;
    solids.extend(grid_of_blocks(
        &[10.65],
        &[3.0, 4.9, 6.8],
        small,
        (0.03, 0.75),
        &by_settle,
    ));
    solids.extend(grid_of_blocks(
        &[4.8, 7.2],
        &[4.0, 6.3],
        (group.0, group.1),
        (0.03, 0.03 + group.2),
        &tables,
    ));
    Ok(space(
        room.with_solids(&solids)?,
        layout(v(12.0, 8.0, 3.0)),
        2.5,
        "unoccupied",
        reported(
            Decay::T30,
            mid((0.6, 1.0)),
            "estimate: no published measurement",
        ),
        vec![
            "a 12 × 8 × 3 m bar room: a chimney breast on the end wall, two splayed bay windows on the street side with curtains (the curtain row), brick over a panelled dado, boards along the bar and carpet over the lounge half",
            "the bar counter and the back bar (bottles and mirror) along one long wall, a high-backed settle along the far end, seven tables with their stools and three oak beams, as solids",
            "each table and its stools is one block: the wooden chairs row over its top, the hard row over the rest; the settle the medium upholstered row over its plan area, the hard row over the rest; the oak beams the parquet row",
        ],
    ))
}

pub fn ballroom() -> Result<Space, Error> {
    // Moulded plaster, mirrors between the pilasters, a panelled dado and drapes; the windows are in
    // their bays now.
    let walls = surface(
        "walls",
        &[
            relief(m::PLASTER, 0.25, 0.4),
            part(m::PLATE_GLASS, 0.15, 0.0),
            part(m::WOOD_LINING, 0.20, 0.0),
            part(m::VELOUR, 0.40, 0.2),
        ],
    )?;
    // The banquettes that were a quarter of this floor are solids now: a sprung dance floor with a
    // carpet border.
    let floor = surface(
        "floor",
        &[part(m::WOOD_FLOOR, 0.5, 0.0), part(m::CARPET, 0.5, 0.01)],
    )?;
    // A suspended fibrous-plaster ceiling, coffered all over, so the coffers' depth is the whole
    // part's: plasterboard on studs over an empty cavity is the nearest row.
    let ceiling = surface("coffered ceiling", &[part(m::PLASTERBOARD, 1.0, 0.6)])?;
    let bay = || -> Result<[Material; 3], Error> {
        Ok([
            surface("window bay floor", &[part(m::CARPET, 1.0, 0.01)])?,
            surface("window bay soffit", &[part(m::PLASTER, 1.0, 0.0)])?,
            surface(
                "tall windows and drapes",
                &[
                    part(m::GLASS, 0.4, 0.0),
                    part(m::VELOUR, 0.5, 0.2),
                    part(m::PLASTER, 0.1, 0.0),
                ],
            )?,
        ])
    };
    let stage_house = [
        surface("bandstand floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
        surface("bandstand ceiling", &[part(m::PLASTER, 1.0, 0.0)])?,
        surface(
            "bandstand curtains",
            &[part(m::VELOUR, 0.75, 0.2), part(m::PLASTER, 0.25, 0.0)],
        )?,
    ];
    // The plan: a 36 × 20 m hall 10 m high, a bandstand 4 m deep behind a proscenium 7.5 m high
    // at the x = 0 end, and six tall windows in bays 0.6 m deep between the pilasters of the y = 0
    // wall, their heads at 7 m.
    let (span, count, width) = ((2.0, 30.0), 7, 0.8);
    let step = (span.1 - span.0 - width) / (count - 1) as f64;
    let bays: Vec<f64> = (0..count - 1)
        .map(|i| span.0 + width + step * i as f64 + 0.5 * (step - width))
        .collect();
    let mut plan = vec![(0.0, 0.0)];
    for &c in &bays {
        plan.extend([(c - 1.2, 0.0), (c + 1.2, 0.0)]);
    }
    plan.extend([
        (36.0, 0.0),
        (36.0, 20.0),
        (0.0, 20.0),
        (0.0, 15.5),
        (0.0, 4.5),
    ]);
    let mut regions = vec![
        Region {
            plan,
            materials: [floor, ceiling, walls],
            height: 10.0,
        },
        Region {
            plan: vec![(-4.0, 4.5), (0.0, 4.5), (0.0, 15.5), (-4.0, 15.5)],
            materials: stage_house,
            height: 7.5,
        },
    ];
    for &c in &bays {
        regions.push(Region {
            plan: vec![
                (c - 1.2, -0.6),
                (c + 1.2, -0.6),
                (c + 1.2, 0.0),
                (c - 1.2, 0.0),
            ],
            materials: bay()?,
            height: 7.0,
        });
    }
    let hall = Room::stepped_regions(&regions)?;
    let pilaster = surface("pilasters", &[part(m::PLASTER, 1.0, 0.0)])?;
    let rib = surface("ceiling ribs", &[part(m::PLASTER, 1.0, 0.0)])?;
    let stage = surface(
        "bandstand",
        &[part(m::WOOD_FLOOR, 0.8, 0.0), part(m::VELOUR, 0.2, 0.1)],
    )?;
    let gallery = surface(
        "gallery",
        &[part(m::PLASTER, 0.6, 0.0), part(m::WOOD_FLOOR, 0.4, 0.0)],
    )?;
    let chandelier = surface(
        "chandeliers",
        &[part(m::GLASS, 0.5, 0.0), part(m::HARD, 0.5, 0.3)],
    )?;
    let (cushion, back) = ((0.5, 0.42), (0.17, 0.92));
    // The banquettes' upholstered row over their plan area (cushion and back seen from above), the
    // hard row over the rest of their faces.
    let share = (cushion.0 + back.0) / (2.0 * (cushion.0 + cushion.1) + 2.0 * (back.0 + back.1));
    let banquette = surface(
        "banquettes",
        &[
            part(m::MEDIUM_SEATS, share, 0.6),
            part(m::HARD, 1.0 - share, 0.0),
        ],
    )?;
    // Pilasters on a 1 m dado along both long walls, with ribs across the ceiling over them.
    let mut solids = pilasters_and_ribs(
        v(36.0, 20.0, 10.0),
        Axis::X,
        span,
        count,
        (width, 0.6, (1.0, 6.5)),
        (count, (9.0, 9.45), 0.5),
        &pilaster,
        &rib,
    );
    solids.extend([
        // The bandstand, its apron 2.5 m into the hall.
        block((-3.95, 2.5), (4.55, 15.45), (0.03, 1.0), &stage),
        // A gallery across the far end, its balustrade and three columns under its front.
        block((31.0, 35.95), (0.05, 19.95), (4.5, 4.8), &gallery),
        block((31.0, 31.15), (0.05, 19.95), (4.85, 5.9), &gallery),
    ]);
    for y in [4.8, 9.8, 14.8] {
        solids.push(block((31.3, 31.7), (y, y + 0.4), (0.03, 4.45), &pilaster));
    }
    // Four stepped rows of upholstered seats on the gallery.
    let (bank, share) = bank_facing_minus_x((31.4, 4.85), (4, 0.85, 0.3), (0.6, 19.4), &pilaster);
    let gallery_seats = surface(
        "gallery seats",
        &[part(m::SEATS, share, 0.45), part(m::HARD, 1.0 - share, 0.0)],
    )?;
    solids.push(Prism {
        material: gallery_seats,
        ..bank
    });
    // Three chandeliers down the room's centre line.
    for x in [9.0, 18.0, 27.0] {
        solids.push(block(
            (x - 0.7, x + 0.7),
            (9.3, 10.7),
            (7.0, 8.6),
            &chandelier,
        ));
    }
    // Banquettes, cushion and back, along both long walls below the dado.
    let run = (2.0, 30.0);
    solids.extend([
        block(
            run,
            (0.25, 0.25 + cushion.0),
            (0.03, 0.03 + cushion.1),
            &banquette,
        ),
        block(run, (0.05, 0.22), (0.03, 0.03 + back.1), &banquette),
        block(run, (19.25, 19.75), (0.03, 0.03 + cushion.1), &banquette),
        block(run, (19.78, 19.95), (0.03, 0.03 + back.1), &banquette),
    ]);
    let (_, positions) = layout(v(36.0, 20.0, 10.0));
    Ok(space(
        hall.with_solids(&solids)?,
        (
            // The band on the bandstand's apron.
            sources(v(1.2, 10.0, 2.3), v(1.2, 7.0, 2.3), v(1.2, 13.0, 2.3)),
            positions,
        ),
        5.0,
        "an empty dance floor, banquettes along the walls",
        reported(
            Decay::T30,
            mid((1.4, 2.2)),
            "estimate: no published measurement",
        ),
        vec![
            "a 36 × 20 × 10 m hall: a curtained bandstand 4 m deep behind a proscenium at one end, its apron into the hall; six tall windows with drapes in bays between the pilasters of one long wall; mirrors (the plate glass row) and drapes on the walls",
            "fourteen pilasters on a dado, seven ceiling ribs, a gallery across the far end with its balustrade, three columns and four stepped rows of seats, three chandeliers and banquettes along both long walls, as solids; the coffers, over the whole ceiling, by depth (0.6 m); the ceiling suspended fibrous plaster, for which the plasterboard row stands in",
            "the banquettes the medium upholstered row over their plan area, the gallery's rows the seats row over theirs, the hard row over the rest of each; a sprung floor with a carpet border",
            "the band plays on the bandstand's apron",
        ],
    ))
}

pub fn large_music_venue() -> Result<Space, Error> {
    // A black box: broadband panels and membrane bass traps over painted block, drapes; the bars
    // and the balcony are solids now.
    let walls = surface(
        "walls",
        &[
            part(m::GLASS_WOOL, 0.35, 0.1),
            part(m::BASS_TRAP, 0.15, 0.3),
            relief(m::BLOCK_PAINTED, 0.40, 0.5),
            part(m::VELOUR, 0.10, 0.2),
        ],
    )?;
    let floor = surface("floor", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?;
    let ceiling = surface(
        "roof",
        &[
            part(m::GLASS_WOOL, 0.3, 0.0),
            part(m::BASS_TRAP, 0.1, 0.3),
            relief(m::HARD, 0.6, 1.0),
        ],
    )?;
    let stage_house = [
        surface("stage house floor", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?,
        surface(
            "stage grid",
            &[part(m::GLASS_WOOL, 0.3, 0.0), relief(m::HARD, 0.7, 1.0)],
        )?,
        surface(
            "stage masking",
            &[part(m::VELOUR, 0.5, 0.2), part(m::BLOCK_PAINTED, 0.5, 0.0)],
        )?,
    ];
    // The plan: the 45 × 30 × 14 m hall, and a stage house 8 m deep and 14 m wide behind an 11 m
    // proscenium at the x = 0 end.
    let room = Room::stepped_regions(&[
        Region {
            plan: vec![
                (0.0, 0.0),
                (45.0, 0.0),
                (45.0, 30.0),
                (0.0, 30.0),
                (0.0, 22.0),
                (0.0, 8.0),
            ],
            materials: [floor, ceiling, walls],
            height: 14.0,
        },
        Region {
            plan: vec![(-8.0, 8.0), (0.0, 8.0), (0.0, 22.0), (-8.0, 22.0)],
            materials: stage_house,
            height: 11.0,
        },
    ])?;
    let stage = surface(
        "stage",
        &[part(m::WOOD_FLOOR, 0.7, 0.0), part(m::VELOUR, 0.3, 0.1)],
    )?;
    let backline = surface(
        "PA arrays and backline",
        &[part(m::WOOD_LINING, 0.6, 0.0), part(m::HARD, 0.4, 0.05)],
    )?;
    let steel = surface("trusses, battens and columns", &[part(m::HARD, 1.0, 0.0)])?;
    let gallery = surface(
        "galleries and parapets",
        &[part(m::HARD, 0.7, 0.0), part(m::WOOD_FLOOR, 0.3, 0.0)],
    )?;
    let bar = surface("bar counters", &[part(m::WOOD_LINING, 1.0, 0.05)])?;
    let back_bar = surface(
        "back bars",
        &[part(m::HARD, 0.6, 0.3), part(m::GLASS, 0.4, 0.0)],
    )?;
    let foh = surface(
        "mixing position",
        &[part(m::WOOD_LINING, 0.7, 0.0), part(m::HARD, 0.3, 0.1)],
    )?;
    // A seated balcony across the rear: five stepped rows over the rear bar, the seats row over
    // their plan area and the hard row over the rest of the bank's faces.
    let (bank, share) = bank_facing_minus_x((39.5, 5.0), (5, 0.9, 0.45), (0.6, 29.4), &steel);
    let balcony_seats = surface(
        "balcony",
        &[part(m::SEATS, share, 0.45), part(m::HARD, 1.0 - share, 0.0)],
    )?;
    let mut solids = vec![
        // The stage, its apron 2.5 m into the hall, with a drum riser, two backline stacks and
        // two lighting battens over it; a line array hung at each side of the proscenium.
        block((-7.95, 2.5), (8.05, 21.95), (0.03, 1.5), &stage),
        block((-5.0, -2.5), (13.0, 17.0), (1.53, 2.0), &stage),
        block((-4.0, -3.2), (10.0, 11.0), (1.53, 3.3), &backline),
        block((-4.0, -3.2), (19.0, 20.0), (1.53, 3.3), &backline),
        block((-7.0, -0.5), (9.0, 9.3), (8.0, 8.3), &steel),
        block((-7.0, -0.5), (20.7, 21.0), (8.0, 8.3), &steel),
        block((0.6, 1.6), (6.0, 7.2), (6.0, 11.5), &backline),
        block((0.6, 1.6), (22.8, 24.0), (6.0, 11.5), &backline),
        // The balcony, its front parapet and three columns under it.
        Prism {
            material: balcony_seats,
            ..bank
        },
        block((39.1, 39.3), (0.6, 29.4), (5.0, 6.1), &gallery),
        // Side galleries along both long walls, each a slab and a parapet.
        block((14.0, 39.0), (0.05, 3.0), (5.0, 5.3), &gallery),
        block((14.0, 39.0), (2.85, 3.0), (5.35, 6.4), &gallery),
        block((14.0, 39.0), (27.0, 29.95), (5.0, 5.3), &gallery),
        block((14.0, 39.0), (27.0, 27.15), (5.35, 6.4), &gallery),
        // A bar under each side gallery, counter and back bar.
        block((26.0, 36.0), (1.2, 1.9), (0.03, 1.1), &bar),
        block((26.0, 36.0), (0.05, 0.5), (0.03, 2.2), &back_bar),
        block((26.0, 36.0), (28.1, 28.8), (0.03, 1.1), &bar),
        block((26.0, 36.0), (29.5, 29.95), (0.03, 2.2), &back_bar),
        // The mixing position on its riser.
        block((26.0, 29.0), (13.0, 17.0), (0.03, 0.4), &foh),
        block((26.5, 27.5), (13.5, 16.5), (0.5, 1.2), &foh),
    ];
    for y in [7.3, 14.8, 22.3] {
        solids.push(block((39.6, 40.0), (y, y + 0.4), (0.03, 4.95), &steel));
    }
    // Six roof trusses across the hall, as beams 1.5 m deep.
    solids.extend(row_of_blocks(
        6,
        Axis::X,
        (6.0, 42.0),
        0.5,
        (0.5, 29.5),
        (12.0, 13.5),
        &steel,
    ));
    Ok(space(
        room.with_solids(&solids)?,
        (
            // The band at the front of the stage; the left and right sources in front of the
            // hung arrays.
            sources(v(1.0, 15.0, 3.2), v(1.9, 6.6, 9.0), v(1.9, 23.4, 9.0)),
            positions(v(14.0, 13.5, 1.6), v(38.0, 17.0, 1.6)),
        ),
        6.5,
        "unoccupied standing floor",
        reported(
            Decay::T30,
            Target::Mean {
                first: 0,
                last: 4,
                range: (1.0, 5.0),
            },
            "Adelman-Larsen & Dammerud 2011 Fig. 2: venues of 7,000–600,000 m³, T30 mean 125 Hz–2 kHz, read off",
        ),
        vec![
            "a black box 45 × 30 × 14 m: absorbent walls and roof with bass traps (the plywood-over-mineral-fibre row), a draped stage house 8 m deep behind an 11 m proscenium",
            "a 1.5 m stage with its apron into the hall, a drum riser, backline and lighting battens; a line array hung at each side of the proscenium; six roof trusses 1.5 m deep, as solids",
            "a seated balcony of five stepped rows across the rear (the seats row over their plan area, the hard row over the rest) with its parapet and three columns, standing galleries along both long walls, a bar under each and a mixing position, as solids",
            "the left and right sources are the hung arrays, the centre the band at the stage front",
        ],
    ))
}

pub fn sports_hall() -> Result<Space, Error> {
    let size = v(44.0, 26.0, 9.0);
    // Painted block with wall bars and impact panelling below, perforated wood panels high up,
    // clerestory glazing.
    let walls = surface(
        "walls",
        &[
            part(m::BLOCK_PAINTED, 0.60, 0.15),
            part(m::WOOD_LINING, 0.15, 0.05),
            part(m::GLASS, 0.10, 0.0),
            part(m::PERFORATED_WOOD, 0.15, 0.05),
        ],
    )?;
    let floor = surface("sprung floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    // A profiled deck, perforated over a third with insulation behind, and rooflights; the trusses
    // are solids now.
    let ceiling = surface(
        "roof",
        &[
            part(m::PERFORATED_METAL, 0.35, 0.2),
            part(m::HARD, 0.55, 0.2),
            part(m::GLASS, 0.10, 0.0),
        ],
    )?;
    let pilaster = surface("wall piers", &[part(m::BLOCK_PAINTED, 1.0, 0.0)])?;
    let truss = surface("roof trusses", &[part(m::HARD, 1.0, 0.0)])?;
    let boards = surface(
        "backboards and gallery front",
        &[part(m::GLASS, 0.6, 0.0), part(m::HARD, 0.4, 0.0)],
    )?;
    let gallery = surface("viewing gallery", &[part(m::HARD, 1.0, 0.0)])?;
    let curtain = surface(
        "divider curtain, stowed",
        &[part(m::CURTAIN, 0.6, 0.2), part(m::HARD, 0.4, 0.0)],
    )?;
    // Telescopic bleachers pulled out along the far end: seven rows of plastic seats, for which
    // the wooden chairs row (no upholstery) stands in over their plan area, the hard row over the
    // rest of the bank's faces.
    let (bank, share) = bank_facing_minus_x((38.2, 0.0), (7, 0.8, 0.3), (2.0, 24.0), &gallery);
    let bleachers = surface(
        "bleachers",
        &[
            part(m::WOODEN_CHAIRS, share, 0.3),
            part(m::HARD, 1.0 - share, 0.0),
        ],
    )?;
    let standing = [Prism {
        material: bleachers,
        ..bank
    }];
    // Eight wall piers on each long wall and eight roof trusses (1.5 m deep) across over them.
    let mut floating = pilasters_and_ribs(
        size,
        Axis::X,
        (2.0, 42.0),
        8,
        (0.6, 0.4, (0.35, 7.3)),
        (8, (7.4, 8.9), 0.4),
        &pilaster,
        &truss,
    );
    floating.extend([
        // A basketball backboard over each end line of the main court.
        block((9.2, 9.25), (12.1, 13.9), (2.9, 3.95), &boards),
        block((34.75, 34.8), (12.1, 13.9), (2.9, 3.95), &boards),
        // The divider curtain rolled up under the roof between two trusses.
        cylinder_along_y((22.0, 7.6), 0.35, 10, (0.6, 25.4), &curtain),
        // A viewing gallery over the entrance at the near end, its slab and glazed front.
        block((0.05, 3.0), (4.0, 22.0), (3.5, 3.8), &gallery),
        block((2.9, 3.0), (4.0, 22.0), (3.85, 4.9), &boards),
    ]);
    Ok(space(
        boxed_with(size, &walls, floor, ceiling, &standing)?.with_solids(&floating)?,
        layout(size),
        5.0,
        "empty, the bleachers pulled out",
        reported(
            Decay::T30,
            mid((1.6, 2.5)),
            "estimate: between a sports hall's 2.0 s design target (survey [40]) and an untreated arena",
        ),
        vec![
            "a 44 × 26 × 9 m hall: a perforated metal deck over a third of the roof, perforated wood panels high on the walls, wall bars and impact panelling by depth",
            "sixteen wall piers and eight roof trusses (1.5 m deep), two basketball backboards, the divider curtain rolled up under the roof and a viewing gallery over the entrance, as solids",
            "telescopic bleachers of seven rows pulled out along the far end, standing on the floor: plastic seats, for which the wooden chairs row stands in over their plan area, the hard row over the rest",
        ],
    ))
}

pub fn velodrome() -> Result<Space, Error> {
    let infield = surface(
        "infield",
        &[part(m::CONCRETE_FLOOR, 0.8, 0.0), relief(m::HARD, 0.2, 1.0)],
    )?;
    // Timber boards on an open frame.
    let track = surface("banked track", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let barrier = surface(
        "track barrier and podium wall",
        &[part(m::HARD, 0.6, 0.1), part(m::GLASS, 0.4, 0.0)],
    )?;
    let concourse = surface("concourse", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?;
    // The outer walls and the roof are lightweight: perforated metal over insulation, solid
    // panels over insulation (the plywood membrane row stands in for them), glazing.
    let walls = surface(
        "outer walls",
        &[
            relief(m::HARD, 0.25, 1.0),
            part(m::GLASS, 0.30, 0.0),
            part(m::PERFORATED_METAL, 0.35, 0.0),
            part(m::BASS_TRAP, 0.10, 0.0),
        ],
    )?;
    let roof = surface(
        "roof",
        &[
            part(m::HARD, 0.10, 0.2),
            part(m::PERFORATED_METAL, 0.45, 0.0),
            part(m::BASS_TRAP, 0.30, 0.0),
            part(m::GLASS, 0.15, 0.0),
        ],
    )?;
    // Every ring is an ellipse about (80, 45) sampled at the same 24 angles, so a tread between
    // two rings is flat, a riser or a wall on one ring is vertical, and the roof's slope between
    // two similar ellipses is planar. From the middle out: the infield to the track's inner edge
    // (55 × 25 m semi-axes), the track 6 m wide banked from 13° on the straights to 42° in the
    // bends, the barrier up to the stands' front at 6 m, five banks of stands each 1.5 m up, a
    // concourse at 13.5 m, the outer wall (80 × 45 m) to the eaves at 26 m and the roof rising to a
    // flat crown at 38 m.
    const N: usize = 24;
    let (eaves, crown, crown_scale) = (26.0, 38.0, 0.6);
    let angle = |k: usize| 2.0 * PI * (k % N) as f64 / N as f64;
    let at = |(a, b): (f64, f64), k: usize, z: f64| {
        v(80.0 + a * angle(k).cos(), 45.0 + b * angle(k).sin(), z)
    };
    let bank_height = |k: usize| {
        let bank = (13.0 + 29.0 * angle(k).cos().powi(2)).to_radians();
        6.0 * bank.tan()
    };
    let (inner, outer_track) = ((55.0, 25.0), (61.0, 31.0));
    let stands: Vec<(f64, f64)> = (0..=5)
        .map(|j| (61.0 + 3.0 * j as f64, 31.0 + 2.2 * j as f64))
        .collect();
    let rim = (80.0, 45.0);
    let top = (crown_scale * rim.0, crown_scale * rim.1);
    let mut faces: Vec<(Vec<Vec3>, usize)> = vec![((0..N).map(|k| at(inner, k, 0.0)).collect(), 0)];
    // A band between ring `a` at heights `za(k)` and ring `b` at `zb(k)`, as quads, or as two
    // triangles each where the heights vary along it.
    let mut band = |a: (f64, f64),
                    za: &dyn Fn(usize) -> f64,
                    b: (f64, f64),
                    zb: &dyn Fn(usize) -> f64,
                    material: usize,
                    split: bool| {
        for k in 0..N {
            let quad = [
                at(a, k, za(k)),
                at(b, k, zb(k)),
                at(b, k + 1, zb(k + 1)),
                at(a, k + 1, za(k + 1)),
            ];
            if split {
                faces.push((vec![quad[0], quad[1], quad[2]], material));
                faces.push((vec![quad[0], quad[2], quad[3]], material));
            } else {
                faces.push((quad.to_vec(), material));
            }
        }
    };
    let flat = |z: f64| move |_: usize| z;
    band(inner, &flat(0.0), outer_track, &bank_height, 1, true);
    band(outer_track, &bank_height, outer_track, &flat(6.0), 2, false);
    let (mut treads, mut risers, mut z) = (0.0, 0.0, 6.0);
    let ring_area = |(a, b): (f64, f64)| 0.5 * N as f64 * a * b * (2.0 * PI / N as f64).sin();
    let ring_perimeter = |(a, b): (f64, f64)| {
        (0..N)
            .map(|k| {
                let (p, q) = (at((a, b), k, 0.0), at((a, b), k + 1, 0.0));
                (q - p).length()
            })
            .sum::<f64>()
    };
    for j in 0..5 {
        band(stands[j], &flat(z), stands[j + 1], &flat(z), 3, false);
        band(
            stands[j + 1],
            &flat(z),
            stands[j + 1],
            &flat(z + 1.5),
            3,
            false,
        );
        treads += ring_area(stands[j + 1]) - ring_area(stands[j]);
        risers += 1.5 * ring_perimeter(stands[j + 1]);
        z += 1.5;
    }
    band(stands[5], &flat(z), rim, &flat(z), 4, false);
    band(rim, &flat(z), rim, &flat(eaves), 5, false);
    band(rim, &flat(eaves), top, &flat(crown), 6, false);
    faces.push(((0..N).rev().map(|k| at(top, k, crown)).collect(), 6));
    // The stands' plastic seats: the wooden chairs row (no upholstery) is the nearest, over the
    // treads' share of the banks' faces (their area seen from above), the hard row over the rest,
    // one blend on treads and risers alike.
    let share = treads / (treads + risers);
    let seating = surface(
        "stands",
        &[
            part(m::WOODEN_CHAIRS, share, 0.3),
            part(m::HARD, 1.0 - share, 0.0),
        ],
    )?;
    let hall = Room::new(
        faces,
        vec![infield, track, barrier, seating, concourse, walls, roof],
    )?;
    let steel = surface("roof trusses", &[part(m::HARD, 1.0, 0.0)])?;
    let cabins = surface(
        "team cabins",
        &[part(m::HARD, 0.6, 0.0), part(m::GLASS, 0.4, 0.0)],
    )?;
    // Five roof trusses across under the crown, 3 m deep, each as long as the roof allows half a
    // metre clear at its top.
    let (truss_top, truss_bottom) = (crown - 0.6, crown - 3.6);
    let scale = 1.0 - (1.0 - crown_scale) * (truss_top - eaves) / (crown - eaves);
    let mut solids: Vec<Prism> = [50.0, 65.0, 80.0, 95.0, 110.0]
        .iter()
        .map(|&x: &f64| {
            let reach = ((x - 80.0).abs() + 0.4) / (scale * rim.0);
            let half = scale * rim.1 * (1.0 - reach * reach).sqrt() - 1.0;
            block(
                (x - 0.4, x + 0.4),
                (45.0 - half, 45.0 + half),
                (truss_bottom, truss_top),
                &steel,
            )
        })
        .collect();
    // Team cabins along both straights inside the track.
    solids.push(block((65.0, 95.0), (23.0, 26.0), (0.03, 2.6), &cabins));
    solids.push(block((65.0, 95.0), (64.0, 67.0), (0.03, 2.6), &cabins));
    Ok(space(
        hall.with_solids(&solids)?,
        (
            sources(v(40.0, 45.0, 3.0), v(40.0, 38.0, 3.0), v(40.0, 52.0, 3.0)),
            // The far listener seated in the second bank of the stand at the far bend.
            positions(v(70.0, 43.0, 1.6), v(144.2, 50.0, 8.7)),
        ),
        12.0,
        "unoccupied",
        reported(
            Decay::T30,
            mid((4.0, 7.0)),
            "estimate: survey row 15's 7 s empty velodrome, a value research notes §21 could not confirm",
        ),
        vec![
            "an oval hall 160 × 90 m of 24 sides: the infield, a 250 m timber track 6 m wide banked from 13° on the straights to 42° in the bends, a barrier to the stands' front at 6 m, five stepped banks of stands all round, a concourse, the outer wall to eaves at 26 m and a roof rising to a flat crown at 38 m",
            "the stands' plastic seats are the wooden chairs row (no upholstery), over the treads' share of the banks' faces, the hard row over the rest; the track is the wood floor row",
            "the outer walls and roof lightweight: perforated metal over insulation, solid panels over insulation (for which the plywood membrane row, bass trap, stands in) and glazing",
            "five roof trusses 3 m deep and two rows of team cabins on the infield, as solids",
            "the far listener sits in the second bank at the far bend",
            "the render ends at 10 s with a 0.5 s fade; metrics come from the uncapped render",
        ],
    ))
}

pub fn village_hall() -> Result<Space, Error> {
    let walls = surface(
        "walls",
        &[
            part(m::PLASTER, 0.50, 0.1),
            part(m::WOOD_LINING, 0.20, 0.1),
            part(m::GLASS, 0.20, 0.0),
            part(m::CURTAIN, 0.10, 0.2),
        ],
    )?;
    // The chairs are stacked against the wall now, as solids: the floor is boards alone.
    let floor = surface("floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    // Boarding and ceiling tiles fixed under the roof; the trusses' tie beams are solids.
    let ceiling = surface(
        "ceiling",
        &[
            part(m::WOOD_LINING, 0.60, 0.05),
            part(m::PLASTERBOARD, 0.25, 0.0),
            part(m::MINERAL_BOARD, 0.15, 0.0),
        ],
    )?;
    let stage_house = [
        surface("stage floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
        surface("stage ceiling", &[part(m::PLASTERBOARD, 1.0, 0.0)])?,
        surface(
            "stage backcloth and legs",
            &[part(m::VELOUR, 0.5, 0.2), part(m::PLASTER, 0.5, 0.0)],
        )?,
    ];
    let porch = [
        surface("porch floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
        surface("porch ceiling", &[part(m::PLASTER, 1.0, 0.0)])?,
        surface(
            "entrance doors",
            &[part(m::WOOD_LINING, 0.7, 0.0), part(m::GLASS, 0.3, 0.0)],
        )?,
    ];
    // The plan: a hall 17.5 × 11 m and 7 m high under its trusses, a stage 4.5 m deep behind a
    // proscenium 4.5 m high at the x = 0 end, and the entrance doors in a recess 0.4 m deep at the
    // other end.
    let room = Room::stepped_regions(&[
        Region {
            plan: vec![
                (4.5, 0.0),
                (22.0, 0.0),
                (22.0, 4.7),
                (22.0, 6.3),
                (22.0, 11.0),
                (4.5, 11.0),
                (4.5, 9.5),
                (4.5, 1.5),
            ],
            materials: [floor, ceiling, walls],
            height: 7.0,
        },
        Region {
            plan: vec![(0.0, 1.5), (4.5, 1.5), (4.5, 9.5), (0.0, 9.5)],
            materials: stage_house,
            height: 4.5,
        },
        Region {
            plan: vec![(22.0, 4.7), (22.4, 4.7), (22.4, 6.3), (22.0, 6.3)],
            materials: porch,
            height: 2.3,
        },
    ])?;
    let timber = surface(
        "tie beams, stage and piano",
        &[part(m::WOOD_LINING, 1.0, 0.0)],
    )?;
    let curtain = surface("stage curtains, open", &[part(m::VELOUR, 1.0, 0.2)])?;
    // Stacks of chairs: the wooden chairs row over their footprint (the chairs seen from above),
    // the hard row over the rest of their faces.
    let stack = (0.5, 0.5, 1.5);
    let share = top_share(stack.0, stack.1, stack.2);
    let chairs = surface(
        "stacked chairs",
        &[
            part(m::WOODEN_CHAIRS, share, 0.3),
            part(m::HARD, 1.0 - share, 0.0),
        ],
    )?;
    let tables = surface("folded tables", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let mut solids = vec![
        // The stage, its apron 0.8 m into the hall, with steps down at the front and the house
        // curtains drawn open either side behind the proscenium.
        block((0.05, 5.3), (1.55, 9.45), (0.03, 0.9), &timber),
        block((5.35, 5.8), (4.9, 6.1), (0.03, 0.45), &timber),
        block((3.9, 4.2), (1.6, 2.2), (0.95, 4.4), &curtain),
        block((3.9, 4.2), (8.8, 9.4), (0.95, 4.4), &curtain),
        // An upright piano and a trolley of folded tables along the y = 11 wall.
        block((6.5, 8.0), (10.3, 10.95), (0.03, 1.3), &timber),
        block((15.0, 16.8), (10.1, 10.95), (0.03, 1.2), &tables),
    ];
    // Five tie beams of the roof trusses across under the ceiling.
    solids.extend(row_of_blocks(
        5,
        Axis::X,
        (6.5, 20.5),
        0.25,
        (0.05, 10.95),
        (6.4, 6.75),
        &timber,
    ));
    // Eight stacks of chairs along the y = 0 wall.
    solids.extend(row_of_blocks(
        8,
        Axis::X,
        (7.0, 18.5),
        stack.0,
        (0.1, 0.1 + stack.1),
        (0.03, 0.03 + stack.2),
        &chairs,
    ));
    let (_, positions) = layout(v(22.0, 11.0, 6.5));
    Ok(space(
        room.with_solids(&solids)?,
        (
            // A speaker on the stage.
            sources(v(3.96, 5.5, 2.5), v(3.96, 2.5, 2.5), v(3.96, 8.5, 2.5)),
            positions,
        ),
        3.5,
        "stacked chairs",
        reported(
            Decay::T30,
            mid((1.2, 1.8)),
            "estimate: no published measurement",
        ),
        vec![
            "a hall 17.5 × 11 × 7 m: a stage 4.5 m deep behind a proscenium 4.5 m high with a backcloth and legs (the velour row), the entrance doors in a recess at the other end; curtains at the windows",
            "the stage with its steps, the house curtains drawn open, five roof-truss tie beams, an upright piano, a trolley of folded tables and eight stacks of chairs, as solids; the ceiling boarded with tiles between",
            "the stacked chairs the wooden chairs row over their footprint, the hard row over the rest",
            "the sources stand on the stage",
        ],
    ))
}

pub fn basement_club() -> Result<Space, Error> {
    // Painted block and old brick with absorbent panels on a fifth; the bar is a solid now.
    let walls = surface(
        "walls",
        &[
            part(m::BLOCK_PAINTED, 0.5, 0.0),
            part(m::GLASS_WOOL, 0.2, 0.05),
            part(m::BRICK, 0.3, 0.0),
        ],
    )?;
    let floor = surface("floor", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?;
    // The concrete slab with panels on a third; the main beams and the big duct are solids, the
    // smaller services by depth.
    let ceiling = surface(
        "ceiling",
        &[part(m::HARD, 0.7, 0.15), part(m::GLASS_WOOL, 0.3, 0.0)],
    )?;
    // The plan: an 18 × 10 m cellar 3 m high, the street stair's enclosure taking the corner at
    // x > 15, y > 7.5.
    let room = Room::extruded(
        &[
            (0.0, 0.0),
            (18.0, 0.0),
            (18.0, 7.5),
            (15.0, 7.5),
            (15.0, 10.0),
            (0.0, 10.0),
        ],
        3.0,
        [floor, ceiling, walls],
    )?;
    let stage = surface(
        "stage",
        &[part(m::WOOD_FLOOR, 0.8, 0.0), part(m::VELOUR, 0.2, 0.1)],
    )?;
    let stack = surface(
        "PA stacks",
        &[part(m::WOOD_LINING, 0.6, 0.0), part(m::HARD, 0.4, 0.05)],
    )?;
    let concrete = surface("columns, beams and duct", &[part(m::HARD, 1.0, 0.0)])?;
    let bar = surface("bar counter", &[part(m::WOOD_LINING, 1.0, 0.05)])?;
    let back_bar = surface(
        "back bar",
        &[part(m::HARD, 0.6, 0.3), part(m::GLASS, 0.4, 0.0)],
    )?;
    let (cushion, back) = ((0.5, 0.42), (0.17, 0.92));
    // The banquette's upholstered row over its plan area, the hard row over the rest.
    let share = (cushion.0 + back.0) / (2.0 * (cushion.0 + cushion.1) + 2.0 * (back.0 + back.1));
    let banquette = surface(
        "banquette",
        &[
            part(m::MEDIUM_SEATS, share, 0.6),
            part(m::HARD, 1.0 - share, 0.0),
        ],
    )?;
    let mut solids = vec![
        // A low stage across the near end, a PA stack on each of its front corners and a drum
        // riser.
        block((0.05, 3.6), (1.0, 9.0), (0.03, 0.5), &stage),
        block((2.4, 3.1), (1.6, 2.8), (0.55, 1.9), &stack),
        block((2.4, 3.1), (7.2, 8.4), (0.55, 1.9), &stack),
        block((0.6, 2.0), (4.0, 6.0), (0.55, 0.8), &stage),
        // The bar along the y = 0 wall, counter and back bar.
        block((8.0, 14.0), (0.8, 1.4), (0.03, 1.1), &bar),
        block((8.0, 14.0), (0.05, 0.45), (0.03, 2.0), &back_bar),
        // Two downstand beams on four columns, and the main duct along the y = 10 wall.
        block((0.3, 17.7), (2.35, 2.65), (2.55, 2.95), &concrete),
        block((0.3, 14.7), (7.35, 7.65), (2.55, 2.95), &concrete),
        block((0.5, 14.5), (8.6, 9.4), (2.45, 2.9), &concrete),
        // A banquette along the y = 10 wall, cushion and back.
        block(
            (5.0, 13.0),
            (9.25, 9.25 + cushion.0),
            (0.03, 0.03 + cushion.1),
            &banquette,
        ),
        block((5.0, 13.0), (9.78, 9.95), (0.03, 0.03 + back.1), &banquette),
    ];
    for (x, y) in [(6.0, 2.5), (6.0, 7.5), (12.0, 2.5), (12.0, 7.5)] {
        solids.push(block(
            (x - 0.2, x + 0.2),
            (y - 0.2, y + 0.2),
            (0.03, 2.5),
            &concrete,
        ));
    }
    Ok(space(
        room.with_solids(&solids)?,
        layout(v(18.0, 10.0, 3.0)),
        3.0,
        "unoccupied standing floor",
        rock_venues(
            "Adelman-Larsen 2010 Table I: 20 rock venues of 655–6,500 m³, T30 mean 250 Hz–2 kHz, a larger class",
        ),
        vec![
            "a low concrete cellar 18 × 10 × 3 m, the street stair's enclosure in one corner; absorbent panels on a fifth of the walls and a third of the slab",
            "a low stage across the near end with a PA stack on each front corner and a drum riser; a bar counter and back bar; four columns under two downstand beams, the main duct and a banquette, as solids",
            "the left and right sources are in front of the PA stacks, the centre the band on the stage",
        ],
    ))
}

pub fn swimming_hall() -> Result<Space, Error> {
    let size = v(50.0, 25.0, 10.0);
    let walls = surface(
        "walls",
        &[
            part(m::TILE, 0.35, 0.0),
            part(m::PERFORATED_WOOD, 0.10, 0.1),
            part(m::GLASS, 0.40, 0.1),
            part(m::BLOCK_PAINTED, 0.15, 0.1),
        ],
    )?;
    // The box's floor is the water, 0.3 m below the surround; the surround is solids standing on
    // it.
    let water = surface("pool", &[part(m::WATER, 1.0, 0.0)])?;
    // A profiled deck perforated over 40 % with insulation behind, and rooflights; the trusses
    // are solids now.
    let ceiling = surface(
        "roof",
        &[
            part(m::PERFORATED_METAL, 0.40, 0.2),
            part(m::HARD, 0.50, 0.2),
            part(m::GLASS, 0.10, 0.0),
        ],
    )?;
    let surround = surface(
        "pool surround",
        &[part(m::TILE, 0.9, 0.0), relief(m::HARD, 0.1, 0.5)],
    )?;
    // A 25 m pool of eight lanes, 19 m wide, in the middle of the hall: the surround is four slabs
    // 0.3 m high round it, a deck 12 m wide at the entrance end, 3 m along each side and 13 m at
    // the far end.
    let deck = |x: (f64, f64), y: (f64, f64)| block(x, y, (0.0, 0.3), &surround);
    let standing = [
        deck((0.05, 11.95), (0.05, 24.95)),
        deck((12.0, 37.0), (0.05, 3.0)),
        deck((12.0, 37.0), (22.0, 24.95)),
        deck((37.05, 49.95), (0.05, 24.95)),
    ];
    let pilaster = surface("wall piers", &[part(m::TILE, 1.0, 0.0)])?;
    let rib = surface("roof trusses", &[part(m::HARD, 1.0, 0.0)])?;
    let gallery = surface(
        "spectator gallery",
        &[part(m::HARD, 0.6, 0.0), part(m::GLASS, 0.4, 0.0)],
    )?;
    let steel = surface("supply duct", &[part(m::HARD, 1.0, 0.0)])?;
    // The gallery's two rows of benches with plastic seats: the wooden chairs row (no upholstery)
    // stands in, over their top, the hard row over the rest.
    let bench = (30.0, 0.5, 0.45);
    let share = top_share(bench.0, bench.1, bench.2);
    let benches = surface(
        "gallery benches",
        &[
            part(m::WOODEN_CHAIRS, share, 0.3),
            part(m::HARD, 1.0 - share, 0.0),
        ],
    )?;
    // Wall piers and roof trusses; the piers of the y = 25 wall behind the gallery are left out.
    let mut floating: Vec<Prism> = pilasters_and_ribs(
        size,
        Axis::X,
        (2.0, 48.0),
        14,
        (0.6, 0.5, (0.65, 6.5)),
        (10, (8.8, 9.25), 0.5),
        &pilaster,
        &rib,
    )
    .into_iter()
    .filter(|p| {
        let x = p.section[0].0;
        !(p.y.0 > 20.0 && p.y.1 < 25.0 && x > 9.0 && x < 41.0 && p.section[2].1 < 7.0)
    })
    .collect();
    floating.extend([
        // A spectator gallery along the y = 25 wall over the side deck: its slab, glass
        // balustrade and two rows of benches.
        block((10.0, 40.0), (21.8, 24.95), (3.5, 3.8), &gallery),
        block((10.0, 40.0), (21.8, 21.95), (3.85, 4.9), &gallery),
        block(
            (10.0, 40.0),
            (22.6, 22.6 + bench.1),
            (3.85, 3.85 + bench.2),
            &benches,
        ),
        block(
            (10.0, 40.0),
            (23.8, 23.8 + bench.1),
            (3.85, 3.85 + bench.2),
            &benches,
        ),
        // The supply duct along the glazed wall under the roof.
        block((2.0, 48.0), (0.7, 1.5), (7.6, 8.2), &steel),
    ]);
    let (sources, _) = layout(size);
    Ok(space(
        boxed_with(size, &walls, water, ceiling, &standing)?.with_solids(&floating)?,
        (
            sources,
            // The listeners stand on the surround, beside the pool and at its far end.
            positions(v(22.5, 1.8, 1.9), v(39.0, 14.5, 1.9)),
        ),
        7.0,
        "empty, still water",
        reported(
            Decay::T30,
            mid((2.0, 3.5)),
            "estimate: above a pool hall's 2.0 s design target (survey [40]), with no absorbers on the walls",
        ),
        vec![
            "a 25 m pool of eight lanes, 19 m wide: its water 0.3 m below a tiled surround of four standing slabs, benches and starting blocks by depth",
            "a perforated deck over 40 % of the roof; perforated wood panels on a tenth of the walls; nineteen wall piers, ten roof trusses and the supply duct along the glazed wall, as solids",
            "a spectator gallery over one side deck with its glass balustrade and two rows of benches, plastic seats for which the wooden chairs row stands in over their top, the hard row over the rest",
            "the sources stand on the entrance deck; the listeners on the surround beside the pool and at its far end",
        ],
    ))
}

pub fn ice_rink() -> Result<Space, Error> {
    // The hall's cross-section (y, z), swept 64 m along x: the rink's walkway and ice, the stand
    // of seven rows along the y = 37 side with a concourse behind its top row, and a pitched roof
    // over trusses.
    let (front, rows, tread, rise) = ((29.5, 1.2), 7, 0.8, 0.4);
    let (width, eaves, ridge) = (37.0, 8.5, 11.0);
    let (floor, walls, stand, concrete, roof) = (0, 1, 2, 3, 4);
    let mut section = vec![((0.0, 0.0), floor), ((front.0, 0.0), concrete)];
    for i in 0..rows {
        let (y, z) = (front.0 + tread * i as f64, front.1 + rise * i as f64);
        section.push(((y, z), stand));
        if i + 1 < rows {
            section.push(((y + tread, z), stand));
        }
    }
    let top = front.1 + rise * (rows - 1) as f64;
    section.extend([
        ((front.0 + tread * rows as f64, top), concrete),
        ((width, top), walls),
        ((width, eaves), roof),
        ((0.5 * width, ridge), roof),
        ((0.0, eaves), walls),
    ]);
    // Plastic seats on the stand: no row for them, the wooden chairs row (no upholstery) stands in,
    // over the treads; the hard row over the risers.
    let share = tread / (tread + rise);
    let materials = vec![
        // No row for ice: the hard row stands for it and for the rubber walkway round it.
        surface("ice and walkway", &[part(m::HARD, 1.0, 0.0)])?,
        surface(
            "walls",
            &[
                part(m::BLOCK_PAINTED, 0.65, 0.1),
                part(m::PERFORATED_METAL, 0.15, 0.1),
                part(m::GLASS, 0.10, 0.0),
                part(m::WOOD_LINING, 0.10, 0.0),
            ],
        )?,
        surface(
            "stand",
            &[
                part(m::WOODEN_CHAIRS, share, 0.3),
                part(m::HARD, 1.0 - share, 0.0),
            ],
        )?,
        surface("stand front and concourse", &[part(m::HARD, 1.0, 0.0)])?,
        // The treated roof: a perforated deck with insulation behind over 48 % of it.
        surface(
            "roof",
            &[
                part(m::PERFORATED_METAL, 0.48, 0.2),
                part(m::HARD, 0.42, 0.2),
                part(m::GLASS, 0.10, 0.0),
            ],
        )?,
    ];
    let room = swept(Axis::X, &section, 64.0, walls, materials)?;
    let boards = surface(
        "rink boards and glass",
        &[part(m::HARD, 0.5, 0.0), part(m::GLASS, 0.5, 0.0)],
    )?;
    let steel = surface(
        "trusses, columns and scoreboard",
        &[part(m::HARD, 1.0, 0.0)],
    )?;
    let balustrade = surface("stand balustrade", &[part(m::GLASS, 1.0, 0.0)])?;
    // A rink 60 × 26 m: boards 1.1 m high with glass above them, to 2.9 m at the ends and 2 m
    // along the sides, square at the corners with a gap there.
    let mut solids = vec![
        block((2.2, 61.8), (1.8, 2.0), (0.03, 2.0), &boards),
        block((2.2, 61.8), (28.0, 28.2), (0.03, 2.0), &boards),
        block((1.8, 2.0), (1.8, 28.2), (0.03, 2.9), &boards),
        block((62.0, 62.2), (1.8, 28.2), (0.03, 2.9), &boards),
        // A glass balustrade along the stand's front row, and a scoreboard over centre ice.
        block((0.5, 63.5), (29.6, 29.7), (1.25, 2.3), &balustrade),
        block((30.5, 33.5), (13.5, 16.5), (5.0, 7.0), &steel),
    ];
    // Eight roof trusses across the hall at the eaves, on columns along both long walls.
    let (count, span, truss) = (8, (4.0, 60.0), 0.4);
    solids.extend(row_of_blocks(
        count,
        Axis::X,
        span,
        truss,
        (0.1, width - 0.1),
        (7.5, 8.3),
        &steel,
    ));
    solids.extend(row_of_blocks(
        count,
        Axis::X,
        span,
        truss,
        (0.05, 0.45),
        (0.03, 7.4),
        &steel,
    ));
    solids.extend(row_of_blocks(
        count,
        Axis::X,
        span,
        truss,
        (width - 0.45, width - 0.05),
        (top + 0.03, 7.4),
        &steel,
    ));
    Ok(space(
        room.with_solids(&solids)?,
        (
            // The sources at one end of the ice, the listeners on it.
            sources(v(12.8, 15.0, 1.5), v(12.8, 12.0, 1.5), v(12.8, 18.0, 1.5)),
            positions(v(29.0, 12.6, 1.4), v(48.8, 17.4, 1.6)),
        ),
        8.0,
        "empty rink, a stand along one side",
        reported(
            Decay::T30,
            Target::Mean {
                first: 1,
                last: 4,
                range: (2.2, 2.2),
            },
            "Eşmebaşı Table 1 (secondary): one treated ice arena of 53,000 m³, 2.2 s over 250 Hz–2 kHz (untreated, 6.2 s over 125 Hz–4 kHz)",
        ),
        vec![
            "a hall 64 × 37 m, 8.5 m to the eaves and 11 m to the ridge, swept from its cross-section: a rink 60 × 26 m and a stand of seven rows along one long side with a concourse behind",
            "no row for ice: the hard row stands for it; the rink boards with their glass, a glass balustrade on the stand, a scoreboard over centre ice, eight roof trusses and their sixteen columns, as solids",
            "the stand's plastic seats: no row for them, the wooden chairs row stands in over the treads, the hard row over the risers",
            "a treated roof: a perforated deck with insulation behind over 48 % of it; perforated panels on 15 % of the walls",
        ],
    ))
}
