use super::*;

/// A plan extruded to `height` with a material of its own on each wall: `plan` is counter-clockwise
/// seen from above, each point carrying the index into `materials` of the wall that leaves it; the
/// floor takes `materials[0]` and the ceiling `materials[1]`. A booth's door on one wall, its
/// window on another and a bass trap across a corner.
fn walled(
    plan: &[((f64, f64), usize)],
    height: f64,
    materials: Vec<Material>,
) -> Result<Room, Error> {
    let mut faces = vec![
        (plan.iter().map(|&((x, y), _)| v(x, y, 0.0)).collect(), 0),
        (
            plan.iter()
                .rev()
                .map(|&((x, y), _)| v(x, y, height))
                .collect(),
            1,
        ),
    ];
    for i in 0..plan.len() {
        let (((ax, ay), material), ((bx, by), _)) = (plan[i], plan[(i + 1) % plan.len()]);
        faces.push((
            vec![
                v(ax, ay, 0.0),
                v(ax, ay, height),
                v(bx, by, height),
                v(bx, by, 0.0),
            ],
            material,
        ));
    }
    Room::new(faces, materials)
}

/// A thin plate whose section runs from `a` to `b` in (x, z), `thick` to the left of a → b, swept
/// along `y`: a music stand's desk, a raised lid, a console's sloping top.
fn plate(a: (f64, f64), b: (f64, f64), thick: f64, y: (f64, f64), material: &Material) -> Prism {
    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
    let length = dx.hypot(dz);
    let (nx, nz) = (-dz / length * thick, dx / length * thick);
    Prism {
        section: vec![a, b, (b.0 + nx, b.1 + nz), (a.0 + nx, a.1 + nz)],
        y,
        material: material.clone(),
    }
}

/// A seat facing +x, its back toward −x: [`seat_facing_minus_x`] mirrored, `x` running from the
/// seat's front edge down through the back's front face to its rear.
fn seat_facing_plus_x(
    (front, back_face, rear): (f64, f64, f64),
    (under, cushion, top): (f64, f64, f64),
    y: (f64, f64),
    material: &Material,
) -> Prism {
    Prism {
        section: vec![
            (rear, under),
            (front, under),
            (front, cushion),
            (back_face, cushion),
            (back_face, top),
            (rear, top),
        ],
        y,
        material: material.clone(),
    }
}

/// The share of `prisms`' faces that is their area seen from above.
fn top_share(prisms: &[Prism]) -> f64 {
    let (mut top, mut faces) = (0.0, 0.0);
    for p in prisms {
        let n = p.section.len();
        let length = p.y.1 - p.y.0;
        let (lo, hi) = p
            .section
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &(x, _)| {
                (lo.min(x), hi.max(x))
            });
        let (mut perimeter, mut twice_area) = (0.0, 0.0);
        for i in 0..n {
            let (a, b) = (p.section[i], p.section[(i + 1) % n]);
            perimeter += (b.0 - a.0).hypot(b.1 - a.1);
            twice_area += a.0 * b.1 - b.0 * a.1;
        }
        top += (hi - lo) * length;
        faces += perimeter * length + twice_area.abs();
    }
    top / faces
}

/// `prisms` as seating: `row`, measured per floor area of seating, over their area seen from
/// above with its depth, and the hard row over the rest of their faces, so the seat is counted
/// once.
fn seating(
    label: &str,
    (row, depth): (m::Row, f64),
    mut prisms: Vec<Prism>,
) -> Result<Vec<Prism>, Error> {
    let share = top_share(&prisms);
    let material = surface(
        label,
        &[part(row, share, depth), part(m::HARD, 1.0 - share, 0.0)],
    )?;
    for p in &mut prisms {
        p.material = material.clone();
    }
    Ok(prisms)
}

/// `prisms` upholstered: [`seating`] with the seats row.
fn upholster(label: &str, prisms: Vec<Prism>) -> Result<Vec<Prism>, Error> {
    seating(label, (m::SEATS, 0.45), prisms)
}

/// A grand piano along y with its case from `(x, y)` over `(width, length)` and its keyboard at
/// the y end, the spine along x: its lid open on the stick at about 35°, hinged on the spine and
/// rising toward +x over the case. Legs, lyre, keyboard and bench are left out.
fn grand_piano(
    (x, y): (f64, f64),
    (width, length): (f64, f64),
    case: &Material,
    lid: &Material,
) -> Vec<Prism> {
    let angle = 35.0_f64.to_radians();
    let hinge = (x + 0.05, 1.0);
    let tip = (hinge.0 + width * angle.cos(), hinge.1 + width * angle.sin());
    vec![
        block((x, x + width), (y, y + length), (0.62, 0.98), case),
        plate(hinge, tip, 0.025, (y + 0.1, y + length - 0.1), lid),
    ]
}

/// A music stand's desk, 0.5 m wide and 0.34 m tall, for a player facing +x (`toward` = 1) or −x
/// (−1): its foot at `(x, 1.0)`, leaning 25° away from the player. The stem is left out.
fn music_stand(x: f64, y: f64, toward: f64, material: &Material) -> Prism {
    let (lean, slant) = (25.0_f64.to_radians(), 0.34);
    let top = (x + toward * slant * lean.sin(), 1.0 + slant * lean.cos());
    let (a, b) = if toward > 0.0 {
        ((x, 1.0), top)
    } else {
        (top, (x, 1.0))
    };
    plate(a, b, 0.02, (y - 0.25, y + 0.25), material)
}

/// A drum kit for a right-handed drummer on a throne centred at `(x, y)`, facing +x (`toward` = 1)
/// or −x (−1), on a floor or riser at height `base`: a kick drum lying along x (a box), a snare, a
/// rack tom, a floor tom, a hi-hat, a ride, a crash and the throne. Stands, pedals and hardware
/// are left out.
fn drum_kit(
    (x, y): (f64, f64),
    base: f64,
    toward: f64,
    drums: &Material,
    metal: &Material,
) -> Vec<Prism> {
    let piece = |dx: (f64, f64), dy: (f64, f64), z: (f64, f64), material: &Material| {
        let (a, b) = (x + toward * dx.0, x + toward * dx.1);
        let (c, d) = (y + toward * dy.0, y + toward * dy.1);
        block(
            (a.min(b), a.max(b)),
            (c.min(d), c.max(d)),
            (base + z.0, base + z.1),
            material,
        )
    };
    vec![
        piece((-0.17, 0.17), (-0.17, 0.17), (0.5, 0.58), drums),
        piece((0.19, 0.55), (0.02, 0.38), (0.51, 0.65), drums),
        piece((0.6, 1.05), (-0.26, 0.3), (0.03, 0.59), drums),
        piece((0.6, 0.9), (0.05, 0.35), (0.7, 0.95), drums),
        piece((0.2, 0.6), (-0.7, -0.3), (0.2, 0.6), drums),
        piece((0.12, 0.48), (0.44, 0.8), (0.88, 0.92), metal),
        piece((0.55, 1.05), (-0.8, -0.3), (1.03, 1.05), metal),
        piece((0.65, 1.1), (0.5, 0.95), (1.28, 1.3), metal),
    ]
}

pub fn vocal_booth() -> Result<Space, Error> {
    // Per wall: the singer's back wall, the window wall the singer faces, the door wall and the
    // side wall, each between corner traps. Panels on the walls are glass wool 50 mm.
    let floor = surface(
        "floor",
        &[part(m::WOOD_FLOOR, 0.6, 0.0), part(m::CARPET, 0.4, 0.01)],
    )?;
    let ceiling = surface(
        "ceiling",
        &[
            part(m::GLASS_WOOL, 0.4, 0.05),
            part(m::PLASTERBOARD, 0.6, 0.0),
        ],
    )?;
    let back = surface(
        "back wall",
        &[
            part(m::GLASS_WOOL, 0.45, 0.05),
            part(m::PLASTERBOARD, 0.55, 0.0),
        ],
    )?;
    let window = surface(
        "control-room window wall",
        &[
            part(m::PLATE_GLASS, 0.30, 0.0),
            part(m::WOOD_LINING, 0.10, 0.0),
            part(m::PLASTERBOARD, 0.60, 0.0),
        ],
    )?;
    let door = surface(
        "door wall",
        &[
            part(m::WOOD_LINING, 0.45, 0.0),
            part(m::GLASS_WOOL, 0.20, 0.05),
            part(m::PLASTERBOARD, 0.35, 0.0),
        ],
    )?;
    let side = surface(
        "side wall",
        &[
            part(m::GLASS_WOOL, 0.35, 0.05),
            part(m::PLASTERBOARD, 0.65, 0.0),
        ],
    )?;
    let trap = surface("corner bass traps", &[part(m::BASS_TRAP, 1.0, 0.0)])?;
    // The plan, 2.4 by 1.9 m: membrane traps across all four corners, 0.4 m along each wall; the
    // door in the y = 0 wall, the window to the control room in the x = 2.4 wall the singer faces.
    let (d, w, s, b, t) = (2, 3, 4, 5, 6);
    let plan = [
        ((0.4, 0.0), d),
        ((2.0, 0.0), t),
        ((2.4, 0.4), w),
        ((2.4, 1.5), t),
        ((2.0, 1.9), s),
        ((0.4, 1.9), t),
        ((0.0, 1.5), b),
        ((0.0, 0.4), t),
    ];
    let room = walled(
        &plan,
        2.4,
        vec![floor, ceiling, door, window, side, back, trap],
    )?;
    let stand = surface("lyric stand", &[part(m::HARD, 1.0, 0.0)])?;
    let stool = surface("stool", &[part(m::PARQUET, 1.0, 0.0)])?;
    let solids = vec![
        // A lyric stand at the singer's left, below the microphone's line; a stool by the back
        // wall. The microphone and its stand are the receivers' detail.
        music_stand(1.0, 1.5, 1.0, &stand),
        block((0.5, 0.82), (1.38, 1.7), (0.72, 0.76), &stool),
    ];
    Ok(Space {
        room: room.with_solids(&solids)?,
        air: Air::standard(),
        sources: sources(v(0.7, 0.95, 1.6), v(0.7, 0.65, 1.6), v(0.7, 1.25, 1.6)),
        positions: positions(v(1.25, 0.85, 1.6), v(1.75, 1.2, 1.5)),
        non_diffuse: false,
        seam_hz: None,
        max_time_s: 1.2,
        occupancy: "a lyric stand and a stool",
        reference: reported(
            Decay::T20,
            Target::Mean {
                first: 1,
                last: 5,
                range: (0.2, 0.4),
            },
            "EBU Tech 3276 §2.3 specification (a target, not a measurement)",
        ),
        notes: vec![
            "a 2.4 × 1.9 m booth with membrane bass traps (the bass trap row) across its four corners",
            "each wall its own blend: glass wool panels behind the singer and on the side wall, the control-room window (the plate glass row) in the wall the singer faces, the door (wood lining) in the other",
            "a wood floor with a rug; a lyric stand (hard) and a stool's seat (parquet) as solids",
        ],
    })
}

pub fn tracking_room() -> Result<Space, Error> {
    let walls = surface(
        "walls",
        &[
            part(m::WOOD_LINING, 0.62, 0.05),
            part(m::PLASTER, 0.35, 0.0),
            part(m::GLASS_WOOL, 0.03, 0.1),
        ],
    )?;
    let window = surface(
        "end wall with the control-room window",
        &[
            part(m::PLATE_GLASS, 0.10, 0.0),
            part(m::WOOD_LINING, 0.57, 0.05),
            part(m::PLASTER, 0.30, 0.0),
            part(m::GLASS_WOOL, 0.03, 0.1),
        ],
    )?;
    let booth = surface(
        "wall with the booth's door and window",
        &[
            part(m::WOOD_LINING, 0.06, 0.0),
            part(m::PLATE_GLASS, 0.04, 0.0),
            part(m::WOOD_LINING, 0.54, 0.05),
            part(m::PLASTER, 0.33, 0.0),
            part(m::GLASS_WOOL, 0.03, 0.1),
        ],
    )?;
    // Rugs under the gobos and the piano.
    let floor = surface(
        "floor",
        &[part(m::WOOD_FLOOR, 0.85, 0.0), part(m::CARPET, 0.15, 0.01)],
    )?;
    let ceiling = surface(
        "ceiling",
        &[
            part(m::WOOD_LINING, 0.6, 0.15),
            part(m::GLASS_WOOL, 0.06, 0.05),
            part(m::PLASTERBOARD, 0.34, 0.0),
        ],
    )?;
    // The splayed plan, no two walls parallel: the window to the control room in the far end
    // wall, the isolation booth's door and window in the long wall opposite y = 0.
    let (wl, win, bo) = (2, 3, 4);
    let plan = [
        ((0.0, 0.0), wl),
        ((9.5, 0.0), win),
        ((9.0, 7.2), bo),
        ((0.4, 6.8), wl),
    ];
    let room = walled(&plan, 4.0, vec![floor, ceiling, walls, window, booth])?;
    let case = surface("piano case", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let lid = surface("piano lid", &[part(m::PARQUET, 1.0, 0.0)])?;
    let wood = surface("riser, bench and drums", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let metal = surface("cymbals", &[part(m::HARD, 1.0, 0.0)])?;
    let gobo = surface(
        "gobos",
        &[
            part(m::GLASS_WOOL, 0.85, 0.0),
            part(m::WOOD_LINING, 0.15, 0.0),
        ],
    )?;
    let amp = surface(
        "amplifiers",
        &[part(m::WOOD_LINING, 0.6, 0.0), part(m::HARD, 0.4, 0.0)],
    )?;
    let trap = surface("corner bass traps", &[part(m::BASS_TRAP, 1.0, 0.0)])?;
    // A 1.6 m grand by the booth wall, its keyboard toward the room, and its bench.
    let mut solids = grand_piano((5.0, 4.7), (1.5, 1.6), &case, &lid);
    solids.push(block((5.4, 6.1), (4.2, 4.55), (0.42, 0.5), &wood));
    // A hollow drum riser in the corner by the control-room window, the kit on it facing the
    // room.
    solids.push(block((6.4, 8.6), (0.3, 2.3), (0.02, 0.32), &wood));
    solids.extend(drum_kit((8.15, 1.3), 0.32, -1.0, &wood, &metal));
    solids.extend([
        // A guitar combo by the y = 0 wall screened by two gobos; a bass cabinet in the far
        // corner of the near end.
        block((3.4, 4.1), (0.25, 0.52), (0.05, 0.57), &amp),
        block((3.0, 4.2), (1.0, 1.1), (0.06, 1.86), &gobo),
        block((4.5, 4.6), (0.2, 1.4), (0.06, 1.86), &gobo),
        block((0.9, 1.5), (5.6, 6.05), (0.05, 1.2), &amp),
        // Membrane traps floor to ceiling in the two corners on the y = 0 wall.
        block((0.12, 0.67), (0.1, 0.65), (0.05, 3.95), &trap),
        block((8.75, 9.3), (0.1, 0.65), (0.05, 3.95), &trap),
    ]);
    Ok(Space {
        room: room.with_solids(&solids)?,
        air: Air::standard(),
        sources: sources(v(2.2, 3.4, 1.3), v(2.2, 2.2, 1.3), v(2.2, 4.6, 1.3)),
        positions: positions(v(4.2, 3.1, 1.6), v(7.8, 4.6, 2.0)),
        non_diffuse: false,
        seam_hz: None,
        max_time_s: 2.5,
        occupancy: "a grand piano, a drum kit on its riser, amplifiers and gobos, no players",
        reference: reported(
            Decay::T30,
            mid((0.7, 1.2)),
            "estimate (research notes §5): no published measurement",
        ),
        notes: vec![
            "splayed walls, so no two are parallel; wood-lined walls with glass wool panels on 3 %, each wall its own blend: the control-room window (the plate glass row) in the far end wall, the booth's door and window in a long wall",
            "as solids: a 1.6 m grand with its lid open and its bench, a drum kit on a hollow riser in a corner, a guitar combo screened by two gobos, a bass cabinet, membrane bass traps (the bass trap row) in two corners",
            "drum shells and heads are the wood lining row, cymbals the hard row, the piano lid's solid wood the parquet row",
        ],
    })
}

pub fn drum_room() -> Result<Space, Error> {
    let size = v(12.0, 10.0, 5.0);
    // Plaster and painted block with glass wool panels and wood panelling on every wall; per wall,
    // the control-room window the drummer faces at x = 12 and double doors in the y = 0 wall.
    let walls = surface(
        "walls",
        &[
            part(m::PLASTER, 0.38, 0.0),
            part(m::BLOCK_PAINTED, 0.27, 0.02),
            part(m::WOOD_LINING, 0.15, 0.05),
            part(m::GLASS_WOOL, 0.20, 0.05),
        ],
    )?;
    let window = surface(
        "wall with the control-room window",
        &[
            part(m::PLATE_GLASS, 0.06, 0.0),
            part(m::PLASTER, 0.35, 0.0),
            part(m::BLOCK_PAINTED, 0.25, 0.02),
            part(m::WOOD_LINING, 0.14, 0.05),
            part(m::GLASS_WOOL, 0.20, 0.05),
        ],
    )?;
    let door = surface(
        "wall with the doors",
        &[
            part(m::PLASTER, 0.35, 0.0),
            part(m::BLOCK_PAINTED, 0.25, 0.02),
            part(m::WOOD_LINING, 0.06, 0.0),
            part(m::WOOD_LINING, 0.14, 0.05),
            part(m::GLASS_WOOL, 0.20, 0.05),
        ],
    )?;
    let floor = surface(
        "floor",
        &[part(m::WOOD_FLOOR, 0.93, 0.0), part(m::CARPET, 0.07, 0.01)],
    )?;
    let ceiling = surface(
        "ceiling",
        &[part(m::PLASTER, 0.7, 0.0), part(m::WOOD_LINING, 0.3, 0.2)],
    )?;
    // The box keeps its parallel hard walls, the class's flutter.
    let (wl, win, dr) = (2, 3, 4);
    let plan = [
        ((0.0, 0.0), dr),
        ((size.x, 0.0), win),
        ((size.x, size.y), wl),
        ((0.0, size.y), wl),
    ];
    let room = walled(&plan, size.z, vec![floor, ceiling, walls, window, door])?;
    let beam = surface("cased ceiling beams", &[part(m::PLASTER, 1.0, 0.0)])?;
    let drums = surface("drums, throne and piano", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let metal = surface("cymbals", &[part(m::HARD, 1.0, 0.0)])?;
    let amp = surface(
        "amplifier",
        &[part(m::WOOD_LINING, 0.6, 0.0), part(m::HARD, 0.4, 0.0)],
    )?;
    let trap = surface("corner bass traps", &[part(m::BASS_TRAP, 1.0, 0.0)])?;
    // The kit on its rug, the drummer facing the control-room window; the sources are the kit.
    let mut solids = drum_kit((2.55, 5.25), 0.0, 1.0, &drums, &metal);
    // Three cased beams across the ceiling.
    for x in [3.0, 6.0, 9.0] {
        solids.push(block((x, x + 0.35), (0.3, 9.7), (4.4, 4.85), &beam));
    }
    solids.extend([
        // An upright piano against the y = 10 wall, a guitar combo by the doors.
        block((7.0, 8.5), (9.3, 9.9), (0.05, 1.3), &drums),
        block((9.5, 10.2), (0.2, 0.47), (0.05, 0.57), &amp),
        // Membrane traps floor to ceiling in the two corners of the window wall.
        block((11.35, 11.9), (0.1, 0.65), (0.05, 4.95), &trap),
        block((11.35, 11.9), (9.35, 9.9), (0.05, 4.95), &trap),
    ]);
    Ok(Space {
        room: room.with_solids(&solids)?,
        air: Air::standard(),
        sources: sources(v(3.0, 5.2, 1.0), v(3.0, 4.2, 1.0), v(3.0, 6.2, 1.0)),
        positions: positions(v(5.0, 4.8, 1.8), v(10.6, 6.6, 3.2)),
        non_diffuse: false,
        seam_hz: None,
        max_time_s: 3.0,
        occupancy: "a drum kit on a rug, an upright piano, an amplifier",
        reference: reported(
            Decay::T30,
            mid((0.8, 1.5)),
            "estimate (research notes §6): no published measurement",
        ),
        notes: vec![
            "parallel hard walls, the class's flutter: plaster and painted block with glass wool panels on a fifth and wood panelling, each wall its own blend; the control-room window (the plate glass row) in the wall the drummer faces, double doors in a long wall",
            "as solids: a drum kit on its rug around the sources (drums wood lining, cymbals hard), three cased beams across the ceiling, an upright piano, a guitar combo, membrane bass traps (the bass trap row) in the two corners of the window wall",
        ],
    })
}

pub fn control_room() -> Result<Space, Error> {
    // The sofa that was a fifth of this floor is a solid now; a rug lies under the console.
    let floor = surface(
        "floor",
        &[part(m::WOOD_FLOOR, 0.65, 0.0), part(m::CARPET, 0.35, 0.01)],
    )?;
    // Beyond the cloud the ceiling is plasterboard with mineral-fibre panels.
    let ceiling = surface(
        "ceiling",
        &[
            part(m::MINERAL_BOARD, 0.35, 0.05),
            part(m::PLASTERBOARD, 0.65, 0.0),
        ],
    )?;
    let front = surface(
        "front wall and live-room window",
        &[
            part(m::PLATE_GLASS, 0.22, 0.0),
            part(m::BASS_TRAP, 0.20, 0.1),
            part(m::MINERAL_BOARD, 0.30, 0.1),
            part(m::PLASTERBOARD, 0.28, 0.0),
        ],
    )?;
    let splay = surface(
        "front splays",
        &[
            part(m::MINERAL_BOARD, 0.45, 0.1),
            part(m::PLASTERBOARD, 0.55, 0.0),
        ],
    )?;
    let side = surface(
        "side wall",
        &[
            part(m::MINERAL_BOARD, 0.10, 0.1),
            part(m::PERFORATED_WOOD, 0.25, 0.05),
            part(m::PLASTERBOARD, 0.65, 0.0),
        ],
    )?;
    let door = surface(
        "side wall with the door",
        &[
            part(m::WOOD_LINING, 0.16, 0.0),
            part(m::MINERAL_BOARD, 0.05, 0.1),
            part(m::PERFORATED_WOOD, 0.20, 0.05),
            part(m::PLASTERBOARD, 0.59, 0.0),
        ],
    )?;
    // The rear wall's wooden diffusers are 0.2 m deep and its membrane traps 0.1 m, so they stay
    // in its blend.
    let rear = surface(
        "rear wall",
        &[
            part(m::WOOD_LINING, 0.45, 0.2),
            part(m::BASS_TRAP, 0.30, 0.1),
            part(m::MINERAL_BOARD, 0.10, 0.1),
            part(m::PLASTERBOARD, 0.15, 0.0),
        ],
    )?;
    // The plan, symmetric about y = 2.6: a front wall 3.4 m wide holding the window to the live
    // room, absorbent splays opening to the room's full 5.2 m at x = 1.8, the door at the back of
    // the y = 0 wall.
    let (fr, sp, sd, dr, re) = (2, 3, 4, 5, 6);
    let plan = [
        ((0.0, 0.9), sp),
        ((1.8, 0.0), dr),
        ((6.2, 0.0), re),
        ((6.2, 5.2), sd),
        ((1.8, 5.2), sp),
        ((0.0, 4.3), fr),
    ];
    let room = walled(
        &plan,
        3.0,
        vec![floor, ceiling, front, splay, side, door, rear],
    )?;
    let hard = surface("placeholder", &[part(m::HARD, 1.0, 0.0)])?;
    let console = surface(
        "console",
        &[part(m::HARD, 0.6, 0.0), part(m::WOOD_LINING, 0.4, 0.0)],
    )?;
    let cabinet = surface(
        "monitors, producer's desk and rack",
        &[part(m::WOOD_LINING, 0.8, 0.0), part(m::HARD, 0.2, 0.0)],
    )?;
    let cloud = surface("ceiling cloud", &[part(m::MINERAL_BOARD, 1.0, 0.0)])?;
    let trap = surface("corner bass traps", &[part(m::BASS_TRAP, 1.0, 0.0)])?;
    let mut solids = vec![
        // The two monitors on stands, toed in by the sources' placement only: the left and right
        // sources stand 0.12 m in front of their baffles. The stands are left out.
        block((0.72, 0.98), (1.17, 1.53), (1.0, 1.62), &cabinet),
        block((0.72, 0.98), (3.67, 4.03), (1.0, 1.62), &cabinet),
        // A large-format console on its pedestals (left out): meter bridge at the back, the work
        // surface sloping down to the armrest in front of the engineer.
        Prism {
            section: vec![
                (1.9, 0.62),
                (2.85, 0.62),
                (2.85, 0.78),
                (2.1, 0.95),
                (2.1, 1.1),
                (1.9, 1.1),
            ],
            y: (1.35, 3.85),
            material: console,
        },
        // An outboard rack by the console's left end, the producer's desk behind the engineer.
        block((2.0, 2.6), (0.15, 0.75), (0.05, 1.2), &cabinet),
        block((3.85, 4.45), (1.7, 3.5), (0.62, 0.95), &cabinet),
        // A cloud of mineral fibre over the mixing position, 0.33 m under the ceiling.
        block((1.6, 4.2), (1.3, 3.9), (2.55, 2.67), &cloud),
    ];
    // Membrane traps floor to ceiling in the two rear corners.
    for y in [(0.08, 0.65), (4.55, 5.12)] {
        solids.push(block((5.55, 6.12), y, (0.05, 2.95), &trap));
    }
    // The engineer's chair and the sofa across the back, where the far listener sits: upholstery
    // as the seats row over their area seen from above, the hard row over the rest.
    solids.extend(upholster(
        "chair and sofa",
        vec![
            seat_facing_minus_x((2.95, 3.45, 3.52), (0.42, 0.52, 1.0), (2.2, 2.7), &hard),
            seat_facing_minus_x((4.95, 5.65, 5.95), (0.12, 0.45, 0.85), (1.85, 3.75), &hard),
            block((4.95, 5.95), (1.65, 1.83), (0.12, 0.65), &hard),
            block((4.95, 5.95), (3.77, 3.95), (0.12, 0.65), &hard),
        ],
    )?);
    Ok(space(
        room.with_solids(&solids)?,
        (
            sources(v(0.9, 2.6, 1.3), v(1.1, 1.35, 1.3), v(1.1, 3.85, 1.3)),
            positions(v(3.2, 2.45, 1.2), v(5.3, 2.9, 1.2)),
        ),
        1.2,
        "a console, monitors, an engineer's chair, a producer's desk and a sofa",
        reported(
            Decay::T20,
            Target::Mean {
                first: 1,
                last: 5,
                range: (0.2, 0.4),
            },
            "EBU Tech 3276 §2.3 specification for listening rooms (a target, not a measurement)",
        ),
        vec![
            "a plan symmetric about the listening axis: a front wall 3.4 m wide with the window to the live room (the plate glass row), absorbent splays opening to 5.2 m, the door in one side wall; each wall its own blend",
            "panels are the mineral-fibre board row, the rear wall's wooden diffusers 0.2 m deep by depth",
            "as solids: two monitors on stands (the left and right sources stand at their baffles), a large-format console, an outboard rack, a producer's desk, a mineral-fibre cloud over the mixing position, membrane bass traps (the bass trap row) in the rear corners",
            "the engineer's chair and the sofa are the seats row over their area seen from above and the hard row over the rest; the far listener sits on the sofa",
        ],
    ))
}

pub fn amp_booth() -> Result<Space, Error> {
    let walls = surface(
        "walls",
        &[
            part(m::MINERAL_BOARD, 0.65, 0.05),
            part(m::PLASTERBOARD, 0.35, 0.0),
        ],
    )?;
    let door = surface(
        "door wall",
        &[
            part(m::WOOD_LINING, 0.50, 0.0),
            part(m::PLATE_GLASS, 0.06, 0.0),
            part(m::MINERAL_BOARD, 0.30, 0.05),
            part(m::PLASTERBOARD, 0.14, 0.0),
        ],
    )?;
    let floor = surface("floor", &[part(m::CARPET, 1.0, 0.01)])?;
    let ceiling = surface(
        "ceiling",
        &[
            part(m::MINERAL_BOARD, 0.6, 0.05),
            part(m::PLASTERBOARD, 0.4, 0.0),
        ],
    )?;
    let trap = surface("corner bass traps", &[part(m::BASS_TRAP, 1.0, 0.0)])?;
    // The plan, 1.6 by 1.4 m: membrane traps across the two corners facing the amplifier, the door
    // with its vision panel in the y = 0 wall.
    let (wl, d, t) = (2, 3, 4);
    let plan = [
        ((0.0, 0.0), d),
        ((1.3, 0.0), t),
        ((1.6, 0.3), wl),
        ((1.6, 1.1), t),
        ((1.3, 1.4), wl),
        ((0.0, 1.4), wl),
    ];
    let room = walled(&plan, 2.2, vec![floor, ceiling, walls, door, trap])?;
    // A 2×12 combo on a stand 0.25 m high (the stand is left out), its baffle facing +x: the
    // cabinet is the wood lining row, its grille cloth and the open back the mineral-fibre row.
    let combo = surface(
        "guitar combo",
        &[
            part(m::WOOD_LINING, 0.7, 0.0),
            part(m::MINERAL_BOARD, 0.3, 0.0),
        ],
    )?;
    let solids = vec![block((0.06, 0.33), (0.35, 1.05), (0.25, 0.77), &combo)];
    Ok(space(
        room.with_solids(&solids)?,
        // The sources are the combo's two speakers, 0.12 m in front of its baffle; the close
        // microphone stands 0.3 m off the grille, the room microphone across the booth.
        (
            sources(v(0.45, 0.7, 0.51), v(0.45, 0.53, 0.51), v(0.45, 0.87, 0.51)),
            positions(v(0.75, 0.55, 0.6), v(1.2, 0.85, 1.1)),
        ),
        0.6,
        "a guitar combo on a stand",
        reported(
            Decay::T20,
            mid((0.05, 0.2)),
            "estimate: an isolation booth, deader than the vocal booth's specification",
        ),
        vec![
            "a 1.6 × 1.4 m booth with membrane bass traps (the bass trap row) across the two corners facing the amplifier",
            "absorbent panels are the mineral-fibre board row; the door wall carries the door (wood lining) and its vision panel (plate glass)",
            "a 2×12 combo on a stand as a solid, wood lining with its grille and open back the mineral-fibre row; the sources are its speakers, the near receiver its close microphone",
        ],
    ))
}

pub fn piano_room() -> Result<Space, Error> {
    let size = v(7.2, 5.6, 3.6);
    // Per wall: three tall windows with curtains drawn beside them in the y = 0 wall; wooden
    // diffusers 0.3 m deep, membrane panels and a curtain on the others; the door in the x = 7.2 wall.
    let window = surface(
        "window wall",
        &[
            part(m::GLASS, 0.32, 0.0),
            part(m::CURTAIN, 0.20, 0.2),
            part(m::PLASTER, 0.48, 0.0),
        ],
    )?;
    let walls = surface(
        "walls",
        &[
            part(m::PLASTER, 0.54, 0.0),
            part(m::WOOD_LINING, 0.35, 0.3),
            part(m::BASS_TRAP, 0.06, 0.1),
            part(m::CURTAIN, 0.05, 0.2),
        ],
    )?;
    let door = surface(
        "wall with the door",
        &[
            part(m::PLASTER, 0.47, 0.0),
            part(m::WOOD_LINING, 0.35, 0.3),
            part(m::WOOD_LINING, 0.10, 0.0),
            part(m::BASS_TRAP, 0.05, 0.1),
            part(m::CURTAIN, 0.03, 0.2),
        ],
    )?;
    let floor = surface(
        "floor",
        &[part(m::WOOD_FLOOR, 0.85, 0.0), part(m::CARPET, 0.15, 0.01)],
    )?;
    let ceiling = surface(
        "ceiling",
        &[
            part(m::PLASTERBOARD, 0.6, 0.0),
            part(m::PERFORATED_WOOD, 0.4, 0.1),
        ],
    )?;
    let (win, wl, dr) = (2, 3, 4);
    let plan = [
        ((0.0, 0.0), win),
        ((size.x, 0.0), dr),
        ((size.x, size.y), wl),
        ((0.0, size.y), wl),
    ];
    let room = walled(&plan, size.z, vec![floor, ceiling, window, walls, door])?;
    let case = surface("piano cases", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let lid = surface("piano lid", &[part(m::PARQUET, 1.0, 0.0)])?;
    let books = surface("shelves of scores", &[part(m::WOOD_LINING, 1.0, 0.3)])?;
    let stand = surface("music stand", &[part(m::HARD, 1.0, 0.0)])?;
    let hard = surface("placeholder", &[part(m::HARD, 1.0, 0.0)])?;
    // A 2.1 m grand along y, its keyboard toward y = 1.75, the lid open toward the room.
    let mut solids = grand_piano((1.05, 1.75), (1.5, 2.1), &case, &lid);
    solids.extend([
        // An upright against the door wall, shelves of scores along the y = 5.6 wall, and a
        // music stand for a singer or player standing at the piano's curve.
        block((6.5, 7.1), (3.9, 5.4), (0.05, 1.3), &case),
        block((2.8, 5.2), (5.25, 5.55), (0.03, 2.1), &books),
        music_stand(3.6, 1.0, -1.0, &stand),
    ]);
    // The piano bench, and the teacher's chair beside it facing the keyboard.
    solids.extend(seating(
        "bench and chair",
        (m::WOODEN_CHAIRS, 0.3),
        vec![
            block((1.4, 2.2), (1.25, 1.6), (0.42, 0.5), &hard),
            block((2.45, 2.9), (1.0, 1.45), (0.4, 0.47), &hard),
            block((2.45, 2.9), (0.95, 0.99), (0.47, 0.85), &hard),
        ],
    )?);
    Ok(space(
        room.with_solids(&solids)?,
        // The sources stand over the grand's soundboard under its lid: the centre mid-case, the
        // left toward the keyboard, the right toward the tail.
        (
            sources(v(1.8, 2.8, 1.15), v(1.8, 2.2, 1.15), v(1.8, 3.4, 1.15)),
            positions(v(3.24, 2.352, 1.4), v(5.616, 3.248, 1.6)),
        ),
        2.5,
        "a grand and an upright piano, shelves, a chair, no players",
        reported(
            Decay::T30,
            octaves([
                (0.7, 0.7),
                (0.6, 0.6),
                (0.6, 0.8),
                (0.6, 0.9),
                (0.7, 1.0),
                (0.6, 0.9),
            ]),
            "Osman Table 1.3 (secondary): two unoccupied teaching studios",
        ),
        vec![
            "three tall windows (the glass row) with curtains beside them in one long wall; wooden diffusers 0.3 m deep by depth, membrane panels (the bass trap row) and a curtain on the others; the door in an end wall",
            "as solids: a 2.1 m grand with its lid open (case wood lining, lid parquet), an upright, shelves of scores (wood lining 0.3 m rough), a music stand, the piano bench and a teacher's chair (the wooden chairs row over their area seen from above, the hard row over the rest)",
            "the sources stand over the grand's soundboard, under its lid",
        ],
    ))
}

pub fn string_room() -> Result<Space, Error> {
    let walls = surface(
        "walls",
        &[
            part(m::WOOD_LINING, 0.45, 0.4),
            part(m::PLASTER, 0.39, 0.2),
            part(m::GLASS_WOOL, 0.10, 0.1),
            part(m::CURTAIN, 0.06, 0.2),
        ],
    )?;
    let doors = surface(
        "wall with the doors",
        &[
            part(m::WOOD_LINING, 0.45, 0.4),
            part(m::WOOD_LINING, 0.06, 0.0),
            part(m::PLASTER, 0.33, 0.2),
            part(m::GLASS_WOOL, 0.10, 0.1),
            part(m::CURTAIN, 0.06, 0.2),
        ],
    )?;
    let window = surface(
        "wall with the control-room window",
        &[
            part(m::WOOD_LINING, 0.45, 0.4),
            part(m::PLATE_GLASS, 0.11, 0.0),
            part(m::PLASTER, 0.28, 0.2),
            part(m::GLASS_WOOL, 0.10, 0.1),
            part(m::CURTAIN, 0.06, 0.2),
        ],
    )?;
    let floor = surface("floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let ceiling = surface(
        "ceiling",
        &[
            part(m::WOOD_LINING, 0.4, 0.5),
            part(m::PLASTERBOARD, 0.4, 0.5),
            part(m::MINERAL_BOARD, 0.2, 0.0),
        ],
    )?;
    // The splayed plan: per wall, double doors in the y = 0 wall and the window to the control
    // room in the far end wall, behind the conductor.
    let plan = [
        ((0.0, 0.0), 3),
        ((11.5, 0.4), 4),
        ((11.0, 8.4), 2),
        ((0.3, 8.0), 2),
    ];
    let room = walled(&plan, 5.2, vec![floor, ceiling, walls, doors, window])?;
    let hard = surface("music stands", &[part(m::HARD, 1.0, 0.0)])?;
    let wood = surface(
        "podium, riser and piano case",
        &[part(m::WOOD_LINING, 1.0, 0.0)],
    )?;
    let lid = surface("piano lid", &[part(m::PARQUET, 1.0, 0.0)])?;
    let beam = surface("ceiling beams", &[part(m::PLASTER, 1.0, 0.0)])?;
    // Ten players in two arcs about the conductor's podium at (5.7, 4.2), each on a chair facing
    // it (axis-aligned, facing +x) with a stand 0.55 m before it; the sources stand among them.
    let podium = (5.7, 4.2);
    let mut chairs = Vec::new();
    let mut solids = Vec::new();
    for (radius, angles) in [
        (2.0, [-60.0, -30.0, 0.0, 30.0, 60.0]),
        (3.3, [-50.0, -25.0, 0.0, 25.0, 50.0]),
    ] {
        for a in angles {
            let a: f64 = f64::to_radians(a);
            let (x, y) = (podium.0 - radius * a.cos(), podium.1 + radius * a.sin());
            chairs.push(seat_facing_plus_x(
                (x + 0.22, x - 0.19, x - 0.23),
                (0.4, 0.47, 0.85),
                (y - 0.22, y + 0.22),
                &hard,
            ));
            solids.push(music_stand(x + 0.55, y, 1.0, &hard));
        }
    }
    // Two double basses at the back on a low riser, the players on high stools.
    solids.push(block((0.9, 1.95), (3.2, 5.2), (0.02, 0.22), &wood));
    for y in [3.725, 4.675] {
        chairs.push(block(
            (1.25, 1.6),
            (y - 0.175, y + 0.175),
            (0.92, 0.98),
            &hard,
        ));
        solids.push(music_stand(2.0, y, 1.0, &hard));
    }
    solids.extend(seating(
        "chairs and stools",
        (m::WOODEN_CHAIRS, 0.3),
        chairs,
    )?);
    // The podium and the conductor's stand, a grand piano in the far corner, and the coffered
    // ceiling's four main beams; its secondary ribs stay in the ceiling's depth.
    solids.extend([
        block((5.3, 6.1), (3.8, 4.6), (0.02, 0.22), &wood),
        music_stand(5.05, 4.5, -1.0, &hard),
    ]);
    solids.extend(grand_piano((8.5, 5.8), (1.5, 2.1), &wood, &lid));
    for x in [2.4, 4.8, 7.2, 9.6] {
        solids.push(block((x, x + 0.3), (0.9, 7.6), (4.75, 5.12), &beam));
    }
    Ok(space(
        room.with_solids(&solids)?,
        (
            sources(v(2.5, 4.2, 1.3), v(2.5, 3.0, 1.3), v(2.5, 5.4, 1.3)),
            positions(v(5.0, 3.9, 1.6), v(9.2, 4.7, 2.2)),
        ),
        3.0,
        "chairs and stands for a string section, a podium, a grand piano, no players",
        reported(
            Decay::T30,
            octaves([
                (0.9, 1.1),
                (0.7, 1.0),
                (0.8, 1.0),
                (0.7, 1.1),
                (0.7, 1.2),
                (0.7, 1.2),
            ]),
            "Osman Table 1.3 (secondary): three choral rehearsal rooms, a neighbour class",
        ),
        vec![
            "splayed walls lined in wood 0.4 m deep, glass wool panels on 10 %, curtains on 6 %, each wall its own blend: double doors in a long wall, the control-room window (the plate glass row) in the far end wall",
            "a coffered ceiling: its four main beams (plaster) as solids, the coffers 0.5 m deep and their absorbent panels in the ceiling's blend",
            "as solids: ten chairs with music stands in two arcs facing a conductor's podium and stand, two bass players' stools and stands on a low riser, a grand piano with its lid open; the chairs and stools are the wooden chairs row over their area seen from above and the hard row over the rest",
            "the sources stand among the players, the near receiver before the podium",
        ],
    ))
}

pub fn stone_live_room() -> Result<Space, Error> {
    // The glazing that was a tenth of these walls is mostly the glazed cart entrance below; a few
    // small windows stay in the stone. Its glass wool panels are gone: the gobo and the sofa below
    // carry that absorption now.
    let walls = surface(
        "walls",
        &[
            part(m::SANDSTONE, 0.68, 0.25),
            part(m::BRICK, 0.28, 0.1),
            part(m::GLASS, 0.04, 0.0),
        ],
    )?;
    let floor = surface(
        "floor",
        &[part(m::WOOD_FLOOR, 0.8, 0.0), part(m::CARPET, 0.2, 0.01)],
    )?;
    let ceiling = surface(
        "ceiling",
        &[
            part(m::WOOD_LINING, 0.6, 0.3),
            part(m::PLASTERBOARD, 0.4, 0.0),
        ],
    )?;
    let entrance = [
        surface("cart entrance floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
        surface("cart entrance lintel", &[part(m::WOOD_LINING, 1.0, 0.0)])?,
        surface(
            "glazed cart entrance",
            &[
                part(m::GLASS, 0.65, 0.0),
                part(m::WOOD_LINING, 0.10, 0.0),
                part(m::SANDSTONE, 0.25, 0.0),
            ],
        )?,
    ];
    let doorway = [
        surface("doorway floor", &[part(m::SANDSTONE, 1.0, 0.0)])?,
        surface("doorway lintel", &[part(m::WOOD_LINING, 1.0, 0.0)])?,
        surface(
            "door and its reveals",
            &[part(m::WOOD_LINING, 0.5, 0.0), part(m::SANDSTONE, 0.5, 0.0)],
        )?,
    ];
    // A converted stone barn: the old cart entrance in the long wall opposite y = 0, 3 m wide and
    // 0.6 m deep in the stone, glazed, its lintel at 3.6 m; a doorway 0.6 m deep in the y = 0
    // wall, its lintel at 2.4 m.
    let at = |x: f64| 7.8 + 0.4 * (9.6 - x) / 9.3;
    let room = Room::stepped_regions(&[
        Region {
            plan: vec![
                (0.0, 0.0),
                (7.5, 0.0),
                (8.7, 0.0),
                (10.0, 0.0),
                (9.6, 7.8),
                (6.5, at(6.5)),
                (3.5, at(3.5)),
                (0.3, 8.2),
            ],
            materials: [floor, ceiling, walls],
            height: 5.0,
        },
        Region {
            plan: vec![
                (3.5, at(3.5)),
                (6.5, at(6.5)),
                (6.5, at(6.5) + 0.6),
                (3.5, at(3.5) + 0.6),
            ],
            materials: entrance,
            height: 3.6,
        },
        Region {
            plan: vec![(8.7, 0.0), (7.5, 0.0), (7.5, -0.6), (8.7, -0.6)],
            materials: doorway,
            height: 2.4,
        },
    ])?;
    // Solid oak, so the parquet row, the page's solid wood, not a lining over an air gap.
    let beam = surface("tie beams", &[part(m::PARQUET, 1.0, 0.0)])?;
    let case = surface("piano case", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let lid = surface("piano lid", &[part(m::PARQUET, 1.0, 0.0)])?;
    let wood = surface("drums, throne and bench", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let metal = surface("cymbals", &[part(m::HARD, 1.0, 0.0)])?;
    let amp = surface(
        "amplifier",
        &[part(m::WOOD_LINING, 0.6, 0.0), part(m::HARD, 0.4, 0.0)],
    )?;
    let gobo = surface(
        "gobo",
        &[
            part(m::GLASS_WOOL, 0.85, 0.0),
            part(m::WOOD_LINING, 0.15, 0.0),
        ],
    )?;
    let hard = surface("placeholder", &[part(m::HARD, 1.0, 0.0)])?;
    // The roof's four timber tie beams across the room; its rafters stay in the ceiling's depth.
    let mut solids: Vec<Prism> = [1.8, 3.9, 6.0, 8.1]
        .iter()
        .map(|&x| block((x, x + 0.25), (0.3, 7.5), (4.2, 4.55), &beam))
        .collect();
    // A drum kit on a rug toward the far end, facing the room; a 1.8 m grand by the glazed
    // entrance with its lid open, and its bench; a guitar combo with a gobo before it.
    solids.extend(drum_kit((7.6, 2.0), 0.0, -1.0, &wood, &metal));
    solids.extend(grand_piano((3.0, 5.6), (1.5, 1.8), &case, &lid));
    solids.extend([
        block((3.4, 4.1), (5.1, 5.45), (0.42, 0.5), &wood),
        block((8.4, 9.1), (6.3, 6.57), (0.05, 0.57), &amp),
        block((7.8, 7.9), (5.6, 6.8), (0.06, 1.86), &gobo),
    ]);
    // A sofa against the near end wall, facing the room.
    solids.extend(upholster(
        "sofa",
        vec![
            seat_facing_plus_x((1.3, 0.6, 0.35), (0.12, 0.45, 0.85), (0.6, 2.6), &hard),
            block((0.35, 1.3), (0.4, 0.58), (0.12, 0.62), &hard),
            block((0.35, 1.3), (2.62, 2.8), (0.12, 0.62), &hard),
        ],
    )?);
    Ok(space(
        room.with_solids(&solids)?,
        (
            sources(v(2.2, 4.0, 1.3), v(2.2, 2.8, 1.3), v(2.2, 5.2, 1.3)),
            positions(v(4.6, 3.7, 1.6), v(8.2, 4.6, 2.0)),
        ),
        3.5,
        "a drum kit, a grand piano, an amplifier and a gobo, a sofa, rugs",
        reported(
            Decay::T30,
            mid((1.2, 1.8)),
            "estimate: above the tracking room's 0.7–1.2 s (research notes §5)",
        ),
        vec![
            "a converted stone barn: rough stone walls take the sandstone row, the page's nearest to rough stone (0.25 m relief), with brick and a few small windows; a wood floor with rugs",
            "the old cart entrance, 3 m wide and 0.6 m deep in the stone, glazed (the glass row) under a timber lintel at 3.6 m; a doorway 0.6 m deep with its door (wood lining)",
            "a boarded ceiling with its rafters by depth (0.3 m), four oak tie beams across the room as solids (the parquet row, the page's solid wood)",
            "as solids: a drum kit on a rug (drums wood lining, cymbals hard), a 1.8 m grand with its lid open and its bench, a guitar combo and a gobo, a sofa (the seats row over its area seen from above, the hard row over the rest)",
        ],
    ))
}

pub fn dead_studio() -> Result<Space, Error> {
    let size = v(9.0, 7.0, 3.5);
    // Drapes over half of every wall, glass wool panels between them; per wall, the window to
    // the control room in the x = 9 end wall and double doors in the y = 7 wall.
    let walls = surface(
        "walls",
        &[
            part(m::VELOUR, 0.50, 0.1),
            part(m::GLASS_WOOL, 0.10, 0.0),
            part(m::PLASTERBOARD, 0.20, 0.0),
            part(m::WOOD_LINING, 0.20, 0.0),
        ],
    )?;
    let window = surface(
        "wall with the control-room window",
        &[
            part(m::VELOUR, 0.45, 0.1),
            part(m::GLASS_WOOL, 0.10, 0.0),
            part(m::PLASTERBOARD, 0.20, 0.0),
            part(m::PLATE_GLASS, 0.12, 0.0),
            part(m::WOOD_LINING, 0.13, 0.0),
        ],
    )?;
    let door = surface(
        "wall with the doors",
        &[
            part(m::VELOUR, 0.45, 0.1),
            part(m::GLASS_WOOL, 0.10, 0.0),
            part(m::PLASTERBOARD, 0.20, 0.0),
            part(m::WOOD_LINING, 0.25, 0.0),
        ],
    )?;
    let floor = surface("floor", &[part(m::CARPET_ON_PAD, 1.0, 0.01)])?;
    let ceiling = surface(
        "ceiling",
        &[
            part(m::GLASS_WOOL, 0.45, 0.0),
            part(m::PLASTERBOARD, 0.55, 0.0),
        ],
    )?;
    let (wl, win, dr) = (2, 3, 4);
    let plan = [
        ((0.0, 0.0), wl),
        ((size.x, 0.0), win),
        ((size.x, size.y), dr),
        ((0.0, size.y), wl),
    ];
    let room = walled(&plan, size.z, vec![floor, ceiling, walls, window, door])?;
    let gobo = surface(
        "gobos",
        &[
            part(m::GLASS_WOOL, 0.85, 0.0),
            part(m::WOOD_LINING, 0.15, 0.0),
        ],
    )?;
    let piano = surface("upright piano", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let trap = surface("corner bass traps", &[part(m::BASS_TRAP, 1.0, 0.0)])?;
    let mut solids = vec![
        // Four gobos, 1.2 m wide and 1.8 m tall, set as two L-shaped screens toward the far end,
        // and an upright piano against the y = 0 wall.
        block((4.8, 6.0), (1.95, 2.05), (0.06, 1.86), &gobo),
        block((6.2, 6.3), (0.85, 2.05), (0.06, 1.86), &gobo),
        block((4.8, 6.0), (4.95, 5.05), (0.06, 1.86), &gobo),
        block((6.2, 6.3), (4.95, 6.15), (0.06, 1.86), &gobo),
        block((6.0, 7.5), (0.1, 0.7), (0.05, 1.3), &piano),
    ];
    // Membrane traps floor to ceiling in the four corners.
    for x in [(0.07, 0.62), (8.38, 8.93)] {
        for y in [(0.07, 0.62), (6.38, 6.93)] {
            solids.push(block(x, y, (0.05, 3.45), &trap));
        }
    }
    Ok(space(
        room.with_solids(&solids)?,
        layout(size),
        1.2,
        "gobos and an upright piano",
        reported(
            Decay::T20,
            mid((0.2, 0.4)),
            "estimate: a dead studio of drapes and carpet, no published measurement",
        ),
        vec![
            "drapes over half the walls (the velour row) with glass wool panels between, glass wool over 45 % of the ceiling, carpet on underlay",
            "the window to the control room (the plate glass row) in one end wall, double doors (wood lining) in a long wall",
            "as solids: four glass-wool gobos set as two L-shaped screens, an upright piano, membrane bass traps (the bass trap row) floor to ceiling in the four corners",
        ],
    ))
}

pub fn large_live_room() -> Result<Space, Error> {
    let size = v(14.0, 11.0, 6.0);
    // Glass wool panels are a smaller share than before: the gobos and corner traps below carry
    // the rest of the room's treatment as solids.
    let walls = surface(
        "walls",
        &[
            part(m::WOOD_LINING, 0.43, 0.4),
            part(m::PLASTER, 0.42, 0.4),
            part(m::GLASS, 0.02, 0.0),
            part(m::GLASS_WOOL, 0.13, 0.1),
        ],
    )?;
    let floor = surface("floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let ceiling = surface(
        "ceiling",
        &[
            part(m::WOOD_LINING, 0.4, 0.6),
            part(m::PLASTERBOARD, 0.6, 0.6),
        ],
    )?;
    let window = [
        surface("window bay floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
        surface("window bay soffit", &[part(m::PLASTERBOARD, 1.0, 0.0)])?,
        surface(
            "control-room glass",
            &[
                part(m::PLATE_GLASS, 0.65, 0.0),
                part(m::WOOD_LINING, 0.35, 0.0),
            ],
        )?,
    ];
    // The plan: an isolation booth built into the far corner (x > 11, y > 8), and the control
    // room's window set in a shallow bay off the x = 0 wall, its glass splayed in plan and its head
    // at 2.8 m, so the wall above it stays.
    let shell = Room::stepped_regions(&[
        Region {
            plan: vec![
                (0.0, 0.0),
                (14.0, 0.0),
                (14.0, 8.0),
                (11.0, 8.0),
                (11.0, 11.0),
                (0.0, 11.0),
                (0.0, 8.0),
                (0.0, 3.0),
            ],
            materials: [floor, ceiling, walls],
            height: size.z,
        },
        Region {
            plan: vec![(0.0, 8.0), (-0.35, 7.6), (-0.9, 3.4), (0.0, 3.0)],
            materials: window,
            height: 2.8,
        },
    ])?;
    let pilaster = surface("pilasters", &[part(m::PLASTER, 1.0, 0.0)])?;
    // Cased beams are plaster: as wood lining over an air gap, their 70 m² made the room a booth.
    let beam = surface("cased ceiling beams", &[part(m::PLASTER, 1.0, 0.0)])?;
    let case = surface("piano case", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let lid = surface("piano lid", &[part(m::PARQUET, 1.0, 0.0)])?;
    let wood = surface("riser, bench and drums", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let metal = surface("cymbals", &[part(m::HARD, 1.0, 0.0)])?;
    let gobo = surface(
        "gobos",
        &[
            part(m::GLASS_WOOL, 0.85, 0.0),
            part(m::WOOD_LINING, 0.15, 0.0),
        ],
    )?;
    let amp = surface(
        "amplifiers",
        &[part(m::WOOD_LINING, 0.6, 0.0), part(m::HARD, 0.4, 0.0)],
    )?;
    // Membrane traps, which take the low end and leave a live room live above it.
    let trap = surface("corner bass traps", &[part(m::BASS_TRAP, 1.0, 0.0)])?;
    let diffuser = surface("diffusers", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    // Pilasters along both long walls and beams across the ceiling, clear of the booth.
    let mut solids = pilasters_and_ribs(
        size,
        Axis::X,
        (1.5, 10.5),
        5,
        (0.5, 0.3, (0.35, 5.2)),
        (5, (5.45, 5.85), 0.35),
        &pilaster,
        &beam,
    );
    // A grand piano along y, its lid open on the stick at about 35°, rising from the spine at
    // x = 7.5 over the case; its bench at the keyboard end. Legs and lyre are left out.
    let (angle, length, thick) = (35.0_f64.to_radians(), 1.5, 0.025);
    let hinge = (7.45, 1.0);
    let (ux, uz) = (-angle.cos(), angle.sin());
    let (nx, nz) = (thick * angle.sin(), thick * angle.cos());
    let tip = (hinge.0 + length * ux, hinge.1 + length * uz);
    solids.extend([
        block((6.0, 7.5), (0.8, 2.6), (0.62, 0.95), &case),
        Prism {
            section: vec![
                hinge,
                tip,
                (tip.0 + nx, tip.1 + nz),
                (hinge.0 + nx, hinge.1 + nz),
            ],
            y: (0.85, 2.5),
            material: lid,
        },
        block((6.4, 7.1), (2.75, 3.1), (0.05, 0.5), &wood),
    ]);
    // A drum riser by the far long wall with a kit on it: a kick drum lying along y, a snare, a
    // floor tom, a hi-hat, a ride and a crash.
    solids.extend([
        block((5.3, 7.8), (8.0, 10.3), (0.02, 0.32), &wood),
        cylinder_along_y((6.5, 0.63), 0.28, 12, (8.9, 9.35), &wood),
        block((6.0, 6.35), (9.5, 9.85), (0.62, 0.76), &wood),
        block((7.0, 7.4), (9.4, 9.8), (0.38, 0.85), &wood),
        block((5.5, 5.85), (9.6, 9.95), (0.95, 0.98), &metal),
        block((6.9, 7.4), (8.45, 8.95), (1.15, 1.17), &metal),
        block((5.55, 6.0), (8.35, 8.8), (1.3, 1.32), &metal),
    ]);
    // Two gobos screening a guitar amplifier by the near long wall, and a bass cabinet.
    solids.extend([
        block((8.8, 10.0), (1.55, 1.65), (0.06, 1.86), &gobo),
        block((10.45, 10.55), (0.75, 1.95), (0.06, 1.86), &gobo),
        block((9.2, 9.9), (0.6, 0.95), (0.05, 0.65), &amp),
        block((12.3, 12.9), (2.8, 3.4), (0.05, 1.25), &amp),
    ]);
    // Floor-to-ceiling traps in the two rear corners: in all four the low end fell to 0.8 s.
    for (x, y) in [((13.35, 13.9), (0.1, 0.65)), ((13.35, 13.9), (7.35, 7.9))] {
        solids.push(block(x, y, (0.05, 5.9), &trap));
    }
    // Three horizontal triangular diffusers stacked on the rear wall.
    for z in [(1.1, 1.8), (2.1, 2.8), (3.1, 3.8)] {
        solids.push(Prism {
            section: vec![(13.9, z.0), (13.9, z.1), (13.5, 0.5 * (z.0 + z.1))],
            y: (1.3, 6.8),
            material: diffuser.clone(),
        });
    }
    Ok(space(
        shell.with_solids(&solids)?,
        layout(size),
        3.5,
        "a grand piano, a drum kit on its riser, amplifiers and gobos, no players",
        reported(
            Decay::T30,
            mid((1.2, 1.6)),
            "estimate: above the tracking room's 0.7–1.2 s (research notes §5)",
        ),
        vec![
            "an isolation booth built into one corner; the control room's glass (the plate glass row) in a splayed bay off the near wall, its head at 2.8 m",
            "pilasters and ceiling beams as solids, with the walls' diffusers and the coffered ceiling still by depth (0.4 m, 0.6 m)",
            "a grand piano with its lid open, a drum kit on a hollow riser, two gobos around a guitar amplifier, a bass cabinet, membrane bass traps (the bass trap row) in the two rear corners and three diffusers on the rear wall, as solids",
            "drum shells and heads are the wood lining row, cymbals the hard row, the piano lid's solid wood the parquet row",
        ],
    ))
}

pub fn tight_drum_room() -> Result<Space, Error> {
    // The drum rug is a smaller share than before: the kit stands on it as solids now.
    let floor = surface(
        "floor",
        &[part(m::WOOD_FLOOR, 0.7, 0.0), part(m::CARPET, 0.3, 0.01)],
    )?;
    // Beyond the cloud over the kit.
    let ceiling = surface(
        "ceiling",
        &[
            part(m::GLASS_WOOL, 0.25, 0.0),
            part(m::PLASTERBOARD, 0.75, 0.0),
        ],
    )?;
    let back = surface(
        "wall behind the drummer",
        &[
            part(m::GLASS_WOOL, 0.30, 0.1),
            part(m::WOOD_LINING, 0.35, 0.0),
            part(m::PLASTERBOARD, 0.35, 0.0),
        ],
    )?;
    let window = surface(
        "wall with the control-room window",
        &[
            part(m::PLATE_GLASS, 0.14, 0.0),
            part(m::GLASS_WOOL, 0.20, 0.1),
            part(m::WOOD_LINING, 0.36, 0.0),
            part(m::PLASTERBOARD, 0.30, 0.0),
        ],
    )?;
    let door = surface(
        "wall with the door",
        &[
            part(m::WOOD_LINING, 0.50, 0.0),
            part(m::GLASS_WOOL, 0.20, 0.1),
            part(m::PLASTERBOARD, 0.30, 0.0),
        ],
    )?;
    let side = surface(
        "side wall",
        &[
            part(m::WOOD_LINING, 0.50, 0.0),
            part(m::GLASS_WOOL, 0.20, 0.1),
            part(m::PLASTERBOARD, 0.30, 0.0),
        ],
    )?;
    let trap = surface("corner bass traps", &[part(m::BASS_TRAP, 1.0, 0.0)])?;
    // The plan, 4.8 by 4.2 m: membrane traps across the two corners behind the drummer, 0.5 m
    // along each wall; the door in the y = 0 wall, the window the drummer faces in x = 4.8.
    let (bk, win, dr, sd, t) = (2, 3, 4, 5, 6);
    let plan = [
        ((0.5, 0.0), dr),
        ((4.8, 0.0), win),
        ((4.8, 4.2), sd),
        ((0.5, 4.2), t),
        ((0.0, 3.7), bk),
        ((0.0, 0.5), t),
    ];
    let room = walled(
        &plan,
        2.8,
        vec![floor, ceiling, back, window, door, side, trap],
    )?;
    let drums = surface("drums and throne", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let metal = surface("cymbals", &[part(m::HARD, 1.0, 0.0)])?;
    let cloud = surface("cloud over the kit", &[part(m::GLASS_WOOL, 1.0, 0.0)])?;
    let mut solids = drum_kit((0.55, 2.1), 0.0, 1.0, &drums, &metal);
    solids.push(block((0.6, 2.2), (1.2, 3.0), (2.42, 2.52), &cloud));
    Ok(space(
        room.with_solids(&solids)?,
        // The sources are the kit: the centre over the snare and the rack tom, the left over the
        // floor tom, the right over the hi-hat. The receivers are room microphones.
        (
            sources(v(1.0, 2.05, 0.9), v(0.95, 1.6, 0.8), v(0.85, 2.72, 1.05)),
            positions(v(2.16, 1.764, 1.4), v(3.744, 2.436, 1.6)),
        ),
        1.5,
        "a drum kit on a rug",
        reported(
            Decay::T30,
            mid((0.3, 0.5)),
            "estimate: a damped drum room, no published measurement",
        ),
        vec![
            "a 4.8 × 4.2 m room with membrane bass traps (the bass trap row) across the two corners behind the drummer; glass wool panels on each wall and over a quarter of the ceiling, the walls between them wood lining",
            "the control-room window (the plate glass row) in the wall the drummer faces, the door in a side wall",
            "a drum kit as solids (kick, snare, rack and floor tom, throne: wood lining; hi-hat, ride and crash: hard) under a glass wool cloud; the sources stand at the kit, the wood floor has a drum rug",
        ],
    ))
}

pub fn rehearsal_room() -> Result<Space, Error> {
    let size = v(6.5, 4.6, 2.8);
    let walls = surface(
        "walls",
        &[
            part(m::BLOCK_PAINTED, 0.70, 0.0),
            part(m::MINERAL_BOARD, 0.18, 0.05),
            part(m::VELOUR, 0.12, 0.1),
        ],
    )?;
    let door = surface(
        "wall with the door",
        &[
            part(m::BLOCK_PAINTED, 0.62, 0.0),
            part(m::MINERAL_BOARD, 0.18, 0.05),
            part(m::WOOD_LINING, 0.12, 0.0),
            part(m::VELOUR, 0.08, 0.1),
        ],
    )?;
    let floor = surface("floor", &[part(m::CARPET_THIN, 1.0, 0.01)])?;
    let ceiling = surface(
        "ceiling",
        &[
            part(m::PLASTERBOARD, 0.8, 0.0),
            part(m::MINERAL_BOARD, 0.2, 0.0),
        ],
    )?;
    let (wl, dr) = (2, 3);
    let plan = [
        ((0.0, 0.0), dr),
        ((size.x, 0.0), wl),
        ((size.x, size.y), wl),
        ((0.0, size.y), wl),
    ];
    let room = walled(&plan, size.z, vec![floor, ceiling, walls, door])?;
    let drums = surface("drums and throne", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let metal = surface("cymbals", &[part(m::HARD, 1.0, 0.0)])?;
    let cabinet = surface(
        "amplifiers, PA and mixer",
        &[part(m::WOOD_LINING, 0.8, 0.0), part(m::HARD, 0.2, 0.0)],
    )?;
    let hard = surface("placeholder", &[part(m::HARD, 1.0, 0.0)])?;
    // A kit in the far corner, the drummer facing the band down the room.
    let mut solids = drum_kit((6.05, 3.75), 0.0, -1.0, &drums, &metal);
    solids.extend([
        // Backline along the y = 0 wall: two guitar combos and a bass cabinet with its head.
        block((2.0, 2.7), (0.1, 0.37), (0.03, 0.55), &cabinet),
        block((3.4, 4.0), (0.1, 0.55), (0.03, 0.95), &cabinet),
        block((4.4, 5.05), (0.1, 0.37), (0.03, 0.55), &cabinet),
        // Two PA speakers on stands in the near corners and the mixer on its table between them.
        block((0.1, 0.45), (0.15, 0.55), (1.2, 1.85), &cabinet),
        block((0.1, 0.45), (4.05, 4.45), (1.2, 1.85), &cabinet),
        block((0.1, 0.7), (1.9, 2.7), (0.7, 0.9), &cabinet),
    ]);
    // A worn sofa along the y = 4.6 wall, facing the backline: a seat, a back and two arms.
    solids.extend(upholster(
        "sofa",
        vec![
            block((1.8, 3.4), (3.75, 4.28), (0.12, 0.45), &hard),
            block((1.8, 3.4), (4.3, 4.5), (0.12, 0.85), &hard),
            block((1.6, 1.78), (3.75, 4.5), (0.12, 0.62), &hard),
            block((3.42, 3.6), (3.75, 4.5), (0.12, 0.62), &hard),
        ],
    )?);
    Ok(space(
        room.with_solids(&solids)?,
        layout(size),
        2.0,
        "amplifiers, a PA and a kit, a sofa, no band",
        reported(
            Decay::T30,
            octaves([
                (0.6, 1.1),
                (0.4, 1.1),
                (0.3, 0.9),
                (0.2, 1.0),
                (0.2, 1.1),
                (0.2, 1.0),
            ]),
            "Osman Table 1.3 (secondary): two ensemble rooms",
        ),
        vec![
            "painted block walls with foam panels (the mineral-fibre board row) on 18 %, blankets and a curtain (the velour row), the door in one long wall, thin carpet",
            "as solids: a drum kit in a far corner (drums wood lining, cymbals hard), two guitar combos and a bass rig along a long wall, two PA speakers on stands and the mixer on its table, a sofa (the seats row over its area seen from above, the hard row over the rest)",
        ],
    ))
}

pub fn broadcast_studio() -> Result<Space, Error> {
    let size = v(8.5, 6.2, 3.3);
    let walls = surface(
        "walls",
        &[
            part(m::PERFORATED_WOOD, 0.50, 0.05),
            part(m::BASS_TRAP, 0.15, 0.1),
            part(m::PLASTERBOARD, 0.35, 0.0),
        ],
    )?;
    let window = surface(
        "wall with the control-room window",
        &[
            part(m::PERFORATED_WOOD, 0.50, 0.05),
            part(m::PLATE_GLASS, 0.14, 0.0),
            part(m::BASS_TRAP, 0.15, 0.1),
            part(m::PLASTERBOARD, 0.21, 0.0),
        ],
    )?;
    let door = surface(
        "wall with the door",
        &[
            part(m::PERFORATED_WOOD, 0.50, 0.05),
            part(m::WOOD_LINING, 0.10, 0.0),
            part(m::BASS_TRAP, 0.15, 0.1),
            part(m::PLASTERBOARD, 0.25, 0.0),
        ],
    )?;
    // The chairs that were a fifth of this floor are the stools and the guest seating below.
    let floor = surface("floor", &[part(m::CARPET, 1.0, 0.01)])?;
    let ceiling = surface(
        "ceiling",
        &[
            part(m::MINERAL_BOARD, 0.6, 0.0),
            part(m::PLASTERBOARD, 0.4, 0.0),
        ],
    )?;
    // Per wall: the window to the control room, 3.2 by 1.2 m, in the y = 0 wall at the
    // presenters' right; the door in the x = 8.5 wall. Screens on the walls are detail.
    let (wl, win, dr) = (2, 3, 4);
    let plan = [
        ((0.0, 0.0), win),
        ((size.x, 0.0), dr),
        ((size.x, size.y), wl),
        ((0.0, size.y), wl),
    ];
    let room = walled(&plan, size.z, vec![floor, ceiling, walls, window, door])?;
    let hard = surface("placeholder", &[part(m::HARD, 1.0, 0.0)])?;
    let top = surface("desk top", &[part(m::PARQUET, 1.0, 0.0)])?;
    let cabinet = surface(
        "desk spine and rack",
        &[part(m::WOOD_LINING, 0.7, 0.0), part(m::HARD, 0.3, 0.0)],
    )?;
    let mut solids = vec![
        // A standing-height presenters' desk across the room, 1.45 by 4.4 m, its top at 1.05 m;
        // under it a spine housing the mixer and the computers. The presenters stand or perch
        // on its near side (the sources), the guests on its far side.
        block((1.95, 3.4), (0.9, 5.3), (1.0, 1.05), &top),
        block((2.45, 2.9), (1.5, 4.7), (0.05, 0.95), &cabinet),
        // An equipment rack in the corner behind the presenters.
        block((0.1, 0.7), (5.45, 6.05), (0.05, 1.8), &cabinet),
        // A coffee table in the guest corner.
        block((6.35, 7.0), (1.2, 2.2), (0.38, 0.42), &top),
    ];
    // High stools on both sides of the desk, a sofa against the far wall and an armchair facing
    // it: upholstery as the seats row over their area seen from above.
    let mut seating = Vec::new();
    for y in [1.364, 3.1, 4.836] {
        seating.push(block(
            (1.34, 1.72),
            (y - 0.19, y + 0.19),
            (0.7, 0.76),
            &hard,
        ));
    }
    for y in [1.75, 2.9, 4.05] {
        seating.push(block(
            (3.63, 4.01),
            (y - 0.19, y + 0.19),
            (0.7, 0.76),
            &hard,
        ));
    }
    seating.extend([
        seat_facing_minus_x((7.3, 7.95, 8.2), (0.12, 0.45, 0.85), (0.8, 2.6), &hard),
        block((7.3, 8.2), (0.6, 0.78), (0.12, 0.62), &hard),
        block((7.3, 8.2), (2.62, 2.8), (0.12, 0.62), &hard),
        seat_facing_plus_x((6.1, 5.55, 5.35), (0.12, 0.45, 0.9), (1.3, 2.1), &hard),
    ]);
    solids.extend(upholster("stools, sofa and armchair", seating)?);
    Ok(space(
        room.with_solids(&solids)?,
        layout(size),
        1.2,
        "a presenters' desk with stools, a guest sofa and armchair",
        reported(
            Decay::T20,
            mid((0.25, 0.45)),
            "estimate: a treated speech studio, no published measurement",
        ),
        vec![
            "perforated wood panels over half the walls and membrane bass traps (the bass trap row) over 15 %, mineral-fibre tiles over 60 % of the ceiling, carpet",
            "the window to the control room (the plate glass row) in one long wall, the door (wood lining) in the far end wall",
            "as solids: a standing-height presenters' desk (its top the parquet row) over a spine housing the equipment, an equipment rack, six high stools, a guest sofa with arms, an armchair and a coffee table",
            "the stools and seating are the seats row over their area seen from above and the hard row over the rest",
        ],
    ))
}
