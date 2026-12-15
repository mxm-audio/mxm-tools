use super::*;

/// A pew's L in (x, z), its legs left out: the seat 0.45 m deep from its front edge `front` to the
/// back's face, the back 0.1 m thick, the underside 0.1 m, the seat 0.45 m and the back 0.95 m above
/// the floor. It faces −x when `toward` is −1 and +x when it is +1.
fn pew(front: f64, toward: f64, y: (f64, f64), material: &Material) -> Prism {
    let back = -toward;
    seat_facing_minus_x(
        (front, front + 0.45 * back, front + 0.55 * back),
        (0.1, 0.45, 0.95),
        y,
        material,
    )
}

/// The share of a seating solid's faces that its seating area is (a pew's or a bank's rows and the
/// spaces between them, seen from above): the seats or pews row lies over that share only.
fn seating_share(solid: &Prism, seating_area: f64) -> f64 {
    let s = &solid.section;
    let n = s.len();
    let (mut perimeter, mut twice_area) = (0.0, 0.0);
    for i in 0..n {
        let (a, b) = (s[i], s[(i + 1) % n]);
        perimeter += (b.0 - a.0).hypot(b.1 - a.1);
        twice_area += a.0 * b.1 - b.0 * a.1;
    }
    let length = solid.y.1 - solid.y.0;
    seating_area / (perimeter * length + twice_area.abs())
}

/// `count` pews in a bank facing `toward` (−1 or +1 along x), each as [`pew`]'s, the first seat's
/// front edge at `front` and the rest every `pitch` behind it, all of `row` over the bank's seating
/// area (its rows and the spaces between them) and the hard row over the rest of their faces.
fn pew_rows(
    label: &str,
    row: m::Row,
    (front, toward): (f64, f64),
    count: usize,
    pitch: f64,
    y: (f64, f64),
) -> Result<Vec<Prism>, Error> {
    let hard = surface(label, &[part(m::HARD, 1.0, 0.0)])?;
    let share = seating_share(&pew(front, toward, y, &hard), pitch * (y.1 - y.0));
    let material = pew_surface(label, row, share)?;
    Ok((0..count)
        .map(|i| pew(front - toward * pitch * i as f64, toward, y, &material))
        .collect())
}

/// Pews of `row` (pews or upholstered seats) over `share` of their faces and the hard row over the
/// rest, so that the row lies once over the seating's floor area.
fn pew_surface(label: &str, row: m::Row, share: f64) -> Result<Material, Error> {
    surface(
        label,
        &[part(row, share, 0.3), part(m::HARD, 1.0 - share, 0.0)],
    )
}

/// A bank of `rows` pews or chairs facing `toward` (−1 or +1 along x) on a timber platform 5 cm
/// thick, as one solid: the L of each row, as [`pew`]'s, stands on the platform, the first seat's
/// front edge at `front` and the rest every `pitch` behind it. `row` lies over the bank's seating
/// area (its rows and the spaces between them), the hard row over the rest of its faces.
fn pew_bank(
    label: &str,
    row: m::Row,
    (front, toward): (f64, f64),
    rows: usize,
    pitch: f64,
    y: (f64, f64),
) -> Result<Prism, Error> {
    let back = -toward;
    let (under, deck, cushion, top) = (0.05, 0.1, 0.45, 0.95);
    let at = |i: usize, d: f64| front + back * (pitch * i as f64 + d);
    let mut section = vec![(at(0, 0.0), under), (at(rows - 1, 0.55), under)];
    for i in (0..rows).rev() {
        section.extend([
            (at(i, 0.55), top),
            (at(i, 0.45), top),
            (at(i, 0.45), cushion),
            (at(i, 0.0), cushion),
        ]);
        if i > 0 {
            section.extend([(at(i, 0.0), deck), (at(i - 1, 0.55), deck)]);
        }
    }
    let mut bank = Prism {
        section,
        y,
        material: surface(label, &[part(m::HARD, 1.0, 0.0)])?,
    };
    let share = seating_share(&bank, rows as f64 * pitch * (y.1 - y.0));
    bank.material = pew_surface(label, row, share)?;
    Ok(bank)
}

/// A platform (a chancel or sanctuary floor a step or two up) floating just clear of the floor:
/// `row` over its top, the floor it stands for, and the hard row over its sides and the underside
/// the real one does not have.
fn platform(x: (f64, f64), y: (f64, f64), z: (f64, f64), row: m::Row) -> Result<Prism, Error> {
    let (a, b, h) = (x.1 - x.0, y.1 - y.0, z.1 - z.0);
    let top = a * b / (2.0 * a * b + 2.0 * (a + b) * h);
    let material = surface(
        "platform",
        &[part(row, top, 0.0), part(m::HARD, 1.0 - top, 0.0)],
    )?;
    Ok(block(x, y, z, &material))
}

/// `room` with the flat ceiling of material `ceiling` (one horizontal face) raised into a vault.
/// Each of `rings` is a copy of the ceiling's outline scaled about `centre` by `(sx, sy)` and raised
/// `rise` above it; between them run planar facets, one per side of the outline (a side's
/// collinear points stay only at the springing, where the walls meet it), and the last ring is
/// closed by a flat cap unless it has no area. A dome scales x and y alike; a barrel vault or a
/// gabled roof along x scales y only, a ridge's last ring to zero. Facets take the ceiling's
/// material, upright ones (a gable, a lunette over an end wall) `upright`.
fn vaulted(
    room: Room,
    ceiling: usize,
    upright: usize,
    centre: (f64, f64),
    rings: &[(f64, f64, f64)],
) -> Result<Room, Error> {
    let Room {
        polygons,
        materials,
    } = room;
    let mut faces: Vec<(Vec<Vec3>, usize)> = Vec::with_capacity(polygons.len() + 16);
    let mut outline = None;
    for p in polygons {
        if outline.is_none() && p.material == ceiling && p.normal.z < -0.999_999 {
            outline = Some(p.vertices);
        } else {
            faces.push((p.vertices, p.material));
        }
    }
    let outline =
        outline.ok_or_else(|| Error::InvalidGeometry("no flat ceiling to vault".into()))?;
    let n = outline.len();
    let corners: Vec<usize> = (0..n)
        .filter(|&i| {
            let (a, b, c) = (outline[(i + n - 1) % n], outline[i], outline[(i + 1) % n]);
            (b - a).cross(c - b).length() > 1e-9 * (b - a).length() * (c - b).length()
        })
        .collect();
    let springing = outline[0].z;
    let at = |i: usize, (sx, sy, rise): (f64, f64, f64)| {
        let p = outline[i];
        v(
            centre.0 + sx * (p.x - centre.0),
            centre.1 + sy * (p.y - centre.1),
            springing + rise,
        )
    };
    let mut add = |mut face: Vec<Vec3>| {
        face.dedup_by(|a, b| (*a - *b).length() < 1e-9);
        while face.len() > 1 && (face[0] - face[face.len() - 1]).length() < 1e-9 {
            face.pop();
        }
        let mut normal = v(0.0, 0.0, 0.0);
        for i in 0..face.len() {
            normal = normal + face[i].cross(face[(i + 1) % face.len()]);
        }
        if face.len() >= 3 && normal.length() > 1e-9 {
            let material = if normal.z.abs() < 1e-9 * normal.length() {
                upright
            } else {
                ceiling
            };
            faces.push((face, material));
        }
    };
    let m = corners.len();
    for k in 0..m {
        let (i0, i1) = (corners[k], corners[(k + 1) % m]);
        let mut face: Vec<Vec3> = Vec::new();
        let mut i = i0;
        loop {
            face.push(outline[i]);
            if i == i1 {
                break;
            }
            i = (i + 1) % n;
        }
        face.extend([at(i1, rings[0]), at(i0, rings[0])]);
        add(face);
        for j in 1..rings.len() {
            add(vec![
                at(i0, rings[j - 1]),
                at(i1, rings[j - 1]),
                at(i1, rings[j]),
                at(i0, rings[j]),
            ]);
        }
    }
    add(corners
        .iter()
        .map(|&i| at(i, rings[rings.len() - 1]))
        .collect());
    Room::new(faces, materials)
}

/// The rings of a vault along x over a plan `half_width` either side of its centre line, rising
/// `rise` to a ridge in `steps` facets a side: elliptical up to a semicircle, pointed (two arcs
/// struck from beyond the centre line) above it. For [`vaulted`].
fn barrel_rings(steps: usize, half_width: f64, rise: f64) -> Vec<(f64, f64, f64)> {
    let r = rise / half_width;
    (1..=steps)
        .map(|j| {
            let f = j as f64 / steps as f64;
            let (across, up) = if r <= 1.0 {
                let t = 0.5 * PI * f;
                (t.cos(), rise * t.sin())
            } else {
                let c = 0.5 * (r * r - 1.0);
                let rho = 1.0 + c;
                let phi = f * (c / rho).acos();
                (rho * phi.cos() - c, half_width * rho * phi.sin())
            };
            (1.0, if j == steps { 0.0 } else { across.max(0.0) }, up)
        })
        .collect()
}

/// The rings of a dome rising `rise` in `rings` rings under a flat cap.
fn dome_rings(rings: usize, rise: f64) -> Vec<(f64, f64, f64)> {
    (1..=rings)
        .map(|j| {
            let e = 0.5 * PI * j as f64 / (rings + 1) as f64;
            (e.cos(), e.cos(), rise * e.sin())
        })
        .collect()
}

/// An arcade along x from `x.0` to `x.1`, `y` thick: `piers` piers each `pier` wide (the first
/// and last responds at its ends) from their foot `z.0`, just clear of the floor, carrying arches
/// that spring at `z.1` and a wall above them to its top `z.2`, as one solid whose section in
/// (x, z) is the wall with its openings. The arches are round, or pointed (equilateral) when
/// `pointed`, in `steps` facets a side.
fn arcade(
    x: (f64, f64),
    (piers, pier): (usize, f64),
    (foot, spring, top): (f64, f64, f64),
    (steps, pointed): (usize, bool),
    y: (f64, f64),
    material: &Material,
) -> Prism {
    let bay = (x.1 - x.0 - pier) / (piers - 1) as f64;
    let span = bay - pier;
    let mut section = vec![(x.0, foot)];
    for b in 0..piers - 1 {
        let left = x.0 + pier + bay * b as f64;
        let right = left + span;
        section.extend([(left, foot), (left, spring)]);
        for k in 1..2 * steps {
            let (px, pz) = if pointed {
                // Each half an arc of radius `span` struck from the opposite springing.
                let (half, s) = if k <= steps {
                    (0, k)
                } else {
                    (1, 2 * steps - k)
                };
                let phi = PI / 3.0 * s as f64 / steps as f64;
                let dx = span * (1.0 - phi.cos());
                (
                    if half == 0 { left + dx } else { right - dx },
                    spring + span * phi.sin(),
                )
            } else {
                let t = PI * (1.0 - k as f64 / (2 * steps) as f64);
                let r = 0.5 * span;
                (left + r + r * t.cos(), spring + r * t.sin())
            };
            section.push((px, pz));
        }
        section.extend([(right, spring), (right, foot)]);
    }
    section.extend([(x.1, foot), (x.1, top), (x.0, top)]);
    Prism {
        section,
        y,
        material: material.clone(),
    }
}

pub fn small_chapel() -> Result<Space, Error> {
    // The pews that were 55 % of this floor are now the pews below. The pews row holds the floor
    // under their blocks (46 % of the nave), so that is the hard row; around them the boards, with
    // a carpet runner up the centre aisle.
    let nave = [
        surface(
            "nave floor",
            &[
                part(m::WOOD_FLOOR, 0.42, 0.0),
                part(m::HARD, 0.46, 0.0),
                part(m::CARPET, 0.12, 0.01),
            ],
        )?,
        surface("timber ceiling", &[part(m::WOOD_LINING, 1.0, 0.1)])?,
        surface(
            "nave walls",
            &[
                part(m::PLASTER, 0.675, 0.0),
                part(m::WOOD_LINING, 0.12, 0.0),
                part(m::LEADED_GLAZING, 0.17, 0.0),
                part(m::VELOUR, 0.035, 0.1),
            ],
        )?,
    ];
    let chancel = [
        surface("chancel floor", &[part(m::SANDSTONE, 1.0, 0.0)])?,
        surface("chancel ceiling", &[part(m::PLASTER, 1.0, 0.0)])?,
        surface(
            "chancel walls",
            &[
                part(m::PLASTER, 0.85, 0.0),
                part(m::LEADED_GLAZING, 0.15, 0.0),
            ],
        )?,
    ];
    let door = [
        surface("porch floor", &[part(m::SANDSTONE, 1.0, 0.0)])?,
        surface("door head", &[part(m::PLASTER, 1.0, 0.0)])?,
        surface(
            "west door and reveals",
            &[part(m::WOOD_LINING, 0.6, 0.0), part(m::PLASTER, 0.4, 0.0)],
        )?,
    ];
    let [nave_floor, nave_ceiling, nave_walls] = nave;
    let [chancel_floor, chancel_ceiling, chancel_walls] = chancel;
    // The plan: a nave with a lower, narrower chancel through its arch at the east (+x) end, and the
    // west door in a reveal 0.6 m deep.
    let room = Room::stepped_regions(&[
        Region {
            plan: vec![
                (0.0, 0.0),
                (13.0, 0.0),
                (13.0, 1.25),
                (13.0, 5.25),
                (13.0, 6.5),
                (0.0, 6.5),
                (0.0, 3.85),
                (0.0, 2.65),
            ],
            materials: [nave_floor, nave_ceiling, nave_walls],
            height: 6.3,
        },
        Region {
            plan: vec![(13.0, 1.25), (16.5, 1.25), (16.5, 5.25), (13.0, 5.25)],
            materials: [chancel_floor, chancel_ceiling, chancel_walls],
            height: 4.5,
        },
        Region {
            plan: vec![(-0.6, 2.65), (0.0, 2.65), (0.0, 3.85), (-0.6, 3.85)],
            materials: door,
            height: 2.7,
        },
    ])?;
    let stone = surface("altar and font", &[part(m::SANDSTONE, 1.0, 0.0)])?;
    let joinery = surface("pulpit and harmonium", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let rail = surface("altar rail", &[part(m::PARQUET, 1.0, 0.0)])?;
    let step = surface("chancel step", &[part(m::SANDSTONE, 1.0, 0.0)])?;
    // Nine pews a side of a 1.1 m centre aisle facing the chancel, 0.95 m apart; the far listener
    // sits in the back pew, the near one two thirds of the way up.
    let mut solids = pew_rows("pews", m::PEWS, (9.6, 1.0), 9, 0.95, (0.4, 2.7))?;
    solids.extend(pew_rows("pews", m::PEWS, (9.6, 1.0), 9, 0.95, (3.8, 6.1))?);
    solids.extend([
        // The chancel floor a step up, the altar against its east wall and the rail across its arch.
        block((13.05, 16.45), (1.3, 5.2), (0.03, 0.18), &step),
        block((15.75, 16.4), (2.45, 4.05), (0.23, 1.0), &stone),
        block((13.1, 13.4), (1.35, 2.85), (0.23, 0.95), &rail),
        block((13.1, 13.4), (3.65, 5.15), (0.23, 0.95), &rail),
        // A pulpit by the arch, a harmonium in the front corner and the font by the door.
        block((12.0, 12.8), (5.35, 6.1), (0.05, 1.3), &joinery),
        block((10.4, 11.2), (0.35, 0.95), (0.05, 1.3), &joinery),
        block((0.5, 1.1), (4.9, 5.5), (0.05, 1.0), &stone),
    ]);
    Ok(Space {
        room: room.with_solids(&solids)?,
        air: Air::standard(),
        sources: sources(v(11.5, 3.25, 1.6), v(11.5, 4.5, 1.6), v(11.5, 2.0, 1.6)),
        positions: positions(v(7.5, 4.4, 1.2), v(1.8, 2.2, 1.2)),
        non_diffuse: false,
        seam_hz: None,
        max_time_s: 4.0,
        occupancy: "unoccupied pews",
        reference: reported(
            Decay::T30,
            octaves([
                (1.17, 1.17),
                (1.51, 1.51),
                (1.75, 1.75),
                (1.84, 1.84),
                (1.86, 1.86),
                (1.60, 1.60),
            ]),
            "Desarnaulds Table 1: one unoccupied chapel of 575 m³ (the second row repeats it)",
        ),
        notes: vec![
            "a nave 13 m by 6.5 m and 6.3 m high under a boarded timber ceiling, a lower, narrower chancel through its arch, and the west door in a reveal 0.6 m deep",
            "eighteen pews either side of a centre aisle as solids, the pews row over their seating area and the hard row over the rest and over the floor beneath them; boards around them with a carpet runner up the aisle; the listeners sit in the pews",
            "the chancel a step up with the altar and the altar rail; a pulpit, a harmonium and a font, as solids",
            "plastered walls with wood panelling over 12 %, leaded windows over 17 % and hangings (velour) over 3.5 %",
            "wave-solved below its Schroeder frequency: at 570 m³ it lies under the catalogue's 1,000 m³ limit",
        ],
    })
}

pub fn stone_church() -> Result<Space, Error> {
    // The R2 church's rows (`examples/render_church.rs`): exposed brick and stone, scattering from
    // the depth rule. The pews that covered its floor are now the pew banks below.
    let brick = || {
        surface(
            "brick walls",
            &[
                part(m::BRICK, 0.85, 0.6),
                part(m::LEADED_GLAZING, 0.15, 0.3),
            ],
        )
    };
    // The aisles' outer walls are plastered.
    let plastered = || {
        surface(
            "aisle walls",
            &[
                part(m::PLASTER, 0.85, 0.6),
                part(m::LEADED_GLAZING, 0.15, 0.3),
            ],
        )
    };
    let stone = || surface("stone", &[part(m::SANDSTONE, 1.0, 0.6)]);
    let flags = || surface("stone flags", &[part(m::SANDSTONE, 1.0, 0.0)]);
    let nave_floor = surface(
        "nave floor",
        &[part(m::SANDSTONE, 0.93, 0.0), part(m::CARPET, 0.07, 0.01)],
    )?;
    // The plan: a nave 15.5 m high between aisles 7.5 m high under lean-to roofs, open to them
    // through the arcades, and a chancel 11 m high through its arch at the east (+x) end.
    let rectangle =
        |x0: f64, x1: f64, y0: f64, y1: f64| vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    let room = Room::stepped_regions(&[
        Region {
            plan: vec![
                (0.0, 2.0),
                (30.0, 2.0),
                (30.0, 3.0),
                (30.0, 9.0),
                (30.0, 10.0),
                (0.0, 10.0),
            ],
            materials: [nave_floor, stone()?, brick()?],
            height: 15.5,
        },
        Region {
            plan: rectangle(0.0, 30.0, -2.0, 2.0),
            materials: [flags()?, stone()?, plastered()?],
            height: 7.5,
        },
        Region {
            plan: rectangle(0.0, 30.0, 10.0, 14.0),
            materials: [flags()?, stone()?, plastered()?],
            height: 7.5,
        },
        Region {
            plan: rectangle(30.0, 40.0, 3.0, 9.0),
            materials: [flags()?, stone()?, stone()?],
            height: 11.0,
        },
    ])?;
    let masonry = surface("piers and arcades", &[part(m::SANDSTONE, 1.0, 0.1)])?;
    let carved = surface("altars and font", &[part(m::SANDSTONE, 1.0, 0.0)])?;
    let step = surface("chancel step", &[part(m::SANDSTONE, 1.0, 0.0)])?;
    let joinery = surface(
        "pulpit, rail and gallery front",
        &[part(m::WOOD_LINING, 1.0, 0.0)],
    )?;
    let gallery = surface(
        "west gallery",
        &[
            part(m::WOOD_FLOOR, 0.5, 0.0),
            part(m::WOOD_LINING, 0.5, 0.0),
        ],
    )?;
    let organ = surface(
        "organ",
        &[part(m::WOOD_LINING, 0.5, 0.0), part(m::HARD, 0.5, 0.5)],
    )?;
    // Six bays of pointed arches on piers 0.9 m square, the last a respond against each end wall.
    let mut solids = Vec::new();
    for y in [(1.55, 2.45), (9.55, 10.45)] {
        solids.push(arcade(
            (0.05, 29.95),
            (7, 0.9),
            (0.05, 3.4, 7.45),
            (3, true),
            y,
            &masonry,
        ));
    }
    // Two banks of eighteen pews either side of a 1 m centre aisle, facing the chancel, each on a
    // timber pew platform over a cavity; the listeners stand in the aisle.
    for y in [(2.6, 5.5), (6.5, 9.4)] {
        solids.extend(pew_rows("pews", m::PEWS, (27.5, 1.0), 18, 0.95, y)?);
        solids.push(platform((10.6, 27.55), y, (0.03, 0.08), m::WOOD_FLOOR)?);
    }
    let stalls = {
        let hard = block((33.5, 37.5), (3.1, 4.0), (0.23, 1.2), &carved);
        pew_surface("choir stalls", m::PEWS, seating_share(&hard, 4.0 * 0.9))?
    };
    solids.extend([
        // The chancel a step up, the altar against its east wall, the rail across its arch and
        // choir stalls facing each other.
        block((30.05, 39.95), (3.05, 8.95), (0.03, 0.18), &step),
        block((38.95, 39.9), (5.0, 7.0), (0.23, 1.05), &carved),
        block((30.15, 30.45), (3.1, 5.6), (0.23, 0.95), &joinery),
        block((30.15, 30.45), (6.4, 8.9), (0.23, 0.95), &joinery),
        block((33.5, 37.5), (3.1, 4.0), (0.23, 1.2), &stalls),
        block((33.5, 37.5), (8.0, 8.9), (0.23, 1.2), &stalls),
        // The pulpit by the chancel arch, a side altar at the east end of the south aisle, the font
        // by the west end.
        block((27.6, 28.6), (8.4, 9.4), (0.05, 2.3), &joinery),
        block((28.95, 29.9), (-1.0, 0.8), (0.05, 1.0), &carved),
        block((1.6, 2.4), (3.0, 3.8), (0.05, 1.0), &carved),
        // A west gallery across the nave with its front and the organ case on it.
        block((0.05, 4.0), (2.5, 9.5), (4.0, 4.4), &gallery),
        block((3.8, 4.0), (2.5, 9.5), (4.45, 5.4), &joinery),
        block((1.2, 2.8), (4.0, 8.0), (4.45, 9.5), &organ),
    ]);
    Ok(Space {
        room: room.with_solids(&solids)?,
        air: Air::standard(),
        sources: sources(v(31.5, 6.0, 1.6), v(31.5, 8.0, 1.6), v(31.5, 4.0, 1.6)),
        positions: positions(v(22.0, 6.4, 1.5), v(6.0, 5.6, 1.5)),
        non_diffuse: false,
        seam_hz: None,
        max_time_s: 8.0,
        occupancy: "unoccupied pews",
        reference: gated(
            Decay::T30,
            octaves([
                (3.09, 4.4),
                (3.32, 5.88),
                (3.31, 6.83),
                (3.22, 6.47),
                (2.73, 5.91),
                (2.16, 4.19),
            ]),
            "Desarnaulds Table 3, Alberdi 2021, Iannace: five unoccupied churches",
        ),
        notes: vec![
            "the R2 church as a nave 15.5 m high between aisles 7.5 m high, open to them through arcades of six pointed bays on piers 0.9 m square, and a chancel 11 m high, all under stone ceilings; the nave's walls exposed brick (the brick row), the aisles' outer walls plastered, leaded windows over 15 % of both; window recesses and roof structure by characteristic depth (0.6 m)",
            "36 pews in two banks either side of a centre aisle as solids, the pews row over their seating area and the hard row over the rest, on timber pew platforms (the wood floor row over their top); a carpet runner over 7 % of the nave floor; the listeners stand in the aisle",
            "the chancel a step up with the altar, the rail and choir stalls facing each other; a pulpit, a side altar in the south aisle, a font, and a west gallery with its front and the organ case, as solids",
        ],
    })
}

pub fn gothic_cathedral() -> Result<Space, Error> {
    let stone_floor = || surface("stone floor", &[part(m::SANDSTONE, 1.0, 0.0)]);
    let vault = || surface("rib vault", &[relief(m::BRICK, 1.0, 0.8)]);
    let high_walls = || {
        surface(
            "triforium and clerestory",
            &[
                relief(m::BRICK, 0.49, 0.6),
                relief(m::SANDSTONE, 0.30, 0.6),
                relief(m::LEADED_GLAZING, 0.12, 0.3),
                part(m::VELOUR, 0.05, 0.1),
                // Tapestries hung flat on the stone: the carpet row is the nearest.
                part(m::CARPET, 0.04, 0.01),
            ],
        )
    };
    // The chairs that were 60 % of this floor are now the chair banks below.
    let nave_floor = surface(
        "nave floor",
        &[part(m::SANDSTONE, 0.7, 0.0), part(m::CARPET, 0.3, 0.01)],
    )?;
    // Carpet before the high altar and down the choir's centre.
    let choir_floor = surface(
        "choir floor",
        &[part(m::SANDSTONE, 0.55, 0.0), part(m::CARPET, 0.45, 0.01)],
    )?;
    let aisle_walls = || {
        surface(
            "aisle walls",
            &[
                relief(m::BRICK, 0.72, 0.6),
                relief(m::LEADED_GLAZING, 0.20, 0.3),
                part(m::VELOUR, 0.04, 0.1),
                part(m::CARPET, 0.04, 0.01),
            ],
        )
    };
    let region = |plan: Vec<(f64, f64)>, materials: [Material; 3], height: f64| Region {
        plan,
        materials,
        height,
    };
    // The plan: a nave and choir between aisles 13 m high, open to them under the arcades,
    // transepts either side of the crossing and a polygonal apse, 30 m high; the nave's pointed
    // vault rises 8 m above its walls, the rest is vaulted flat.
    let shell = Room::stepped_regions(&[
        region(
            vec![(0.0, 12.0), (70.0, 12.0), (70.0, 26.0), (0.0, 26.0)],
            [nave_floor, vault()?, high_walls()?],
            30.0,
        ),
        region(
            vec![(0.0, 4.0), (70.0, 4.0), (70.0, 12.0), (0.0, 12.0)],
            [stone_floor()?, vault()?, aisle_walls()?],
            13.0,
        ),
        region(
            vec![(0.0, 26.0), (70.0, 26.0), (70.0, 34.0), (0.0, 34.0)],
            [stone_floor()?, vault()?, aisle_walls()?],
            13.0,
        ),
        region(
            vec![(70.0, 12.0), (84.0, 12.0), (84.0, 26.0), (70.0, 26.0)],
            [stone_floor()?, vault()?, high_walls()?],
            30.0,
        ),
        region(
            vec![
                (70.0, 0.0),
                (84.0, 0.0),
                (84.0, 12.0),
                (70.0, 12.0),
                (70.0, 4.0),
            ],
            [stone_floor()?, vault()?, high_walls()?],
            30.0,
        ),
        region(
            vec![
                (70.0, 26.0),
                (84.0, 26.0),
                (84.0, 38.0),
                (70.0, 38.0),
                (70.0, 34.0),
            ],
            [stone_floor()?, vault()?, high_walls()?],
            30.0,
        ),
        region(
            vec![
                (84.0, 12.0),
                (106.0, 12.0),
                (110.0, 15.5),
                (111.5, 19.0),
                (110.0, 22.5),
                (106.0, 26.0),
                (84.0, 26.0),
            ],
            [choir_floor, vault()?, high_walls()?],
            30.0,
        ),
    ])?;
    let room = vaulted(shell, 1, 2, (35.0, 19.0), &barrel_rings(3, 7.0, 8.0))?;
    // Dressed stone piers and arches are the sandstone row; the brick row stays on the walls.
    let stone = surface("piers and arcades", &[relief(m::SANDSTONE, 1.0, 0.4)])?;
    let carved = surface("altars, screen and font", &[part(m::SANDSTONE, 1.0, 0.0)])?;
    let joinery = surface(
        "pulpit and gallery front",
        &[part(m::WOOD_LINING, 1.0, 0.0)],
    )?;
    let organ = surface(
        "organ",
        &[part(m::WOOD_LINING, 0.5, 0.0), part(m::HARD, 0.5, 0.5)],
    )?;
    let gallery = surface(
        "organ gallery",
        &[part(m::SANDSTONE, 0.6, 0.0), part(m::WOOD_FLOOR, 0.4, 0.0)],
    )?;
    // Ten bays a side of pointed arches on piers 1.8 m square, springing at 8 m, the last pier a
    // respond against the west wall, the first clear of the crossing pier.
    let mut solids = Vec::new();
    for y in [(11.1, 12.9), (25.1, 26.9)] {
        solids.push(arcade(
            (0.05, 69.95),
            (11, 1.8),
            (0.05, 8.0, 12.95),
            (2, true),
            y,
            &stone,
        ));
    }
    // The four crossing piers, full height, clear of the aisles.
    for (x, y) in [
        ((70.05, 72.3), (10.9, 13.1)),
        ((81.7, 83.95), (10.9, 13.1)),
        ((70.05, 72.3), (24.9, 27.1)),
        ((81.7, 83.95), (24.9, 27.1)),
    ] {
        solids.push(block(x, y, (0.05, 29.95), &stone));
    }
    // Wooden chairs in two banks of 24 rows either side of a 1 m centre aisle in the east half of
    // the nave, facing the crossing; the west half is open.
    for y in [(13.2, 18.6), (19.6, 25.0)] {
        solids.push(pew_bank(
            "chairs",
            m::WOODEN_CHAIRS,
            (66.0, 1.0),
            24,
            0.9,
            y,
        )?);
    }
    let stalls = {
        let hard = block((86.5, 99.5), (12.6, 13.9), (0.05, 1.2), &carved);
        pew_surface("choir stalls", m::PEWS, seating_share(&hard, 13.0 * 1.3))?
    };
    solids.extend([
        // A carpeted platform at the crossing with the nave altar on it; the sources stand behind
        // it.
        platform((72.5, 81.5), (13.3, 24.7), (0.03, 0.48), m::CARPET)?,
        block((76.6, 77.6), (17.5, 20.5), (0.53, 1.48), &carved),
        // A stone screen across the choir's entrance, open at its centre, stalls either side of the
        // choir and the high altar before the apse.
        block((84.3, 85.8), (12.3, 17.6), (0.05, 6.0), &carved),
        block((84.3, 85.8), (20.4, 25.7), (0.05, 6.0), &carved),
        block((86.5, 99.5), (12.6, 13.9), (0.05, 1.2), &stalls),
        block((86.5, 99.5), (24.1, 25.4), (0.05, 1.2), &stalls),
        block((104.0, 105.5), (17.5, 20.5), (0.05, 1.1), &carved),
        // A pulpit raised on the north side of the nave under its sounding board.
        block((52.0, 53.2), (23.9, 25.0), (1.6, 3.0), &joinery),
        block((51.8, 53.4), (23.7, 25.0), (4.0, 4.25), &joinery),
        // The organ on a gallery across the west end, and the font by the west door.
        block((0.05, 4.5), (13.0, 25.0), (10.0, 10.6), &gallery),
        block((4.3, 4.5), (13.0, 25.0), (10.65, 11.7), &joinery),
        block((0.3, 3.5), (14.0, 24.0), (10.65, 24.0), &organ),
        block((5.5, 6.5), (22.5, 23.5), (0.05, 1.0), &carved),
    ]);
    Ok(Space {
        room: room.with_solids(&solids)?,
        air: Air::standard(),
        sources: sources(v(78.0, 19.0, 1.7), v(78.0, 23.0, 1.7), v(78.0, 15.0, 1.7)),
        positions: positions(v(60.0, 18.2, 1.5), v(15.0, 20.5, 1.5)),
        non_diffuse: false,
        seam_hz: None,
        max_time_s: 12.0,
        occupancy: "unoccupied chairs in the nave",
        reference: gated(
            Decay::T30,
            octaves([
                (5.8, 7.1),
                (5.7, 8.41),
                (5.2, 7.38),
                (4.4, 6.08),
                (3.6, 4.61),
                (2.7, 3.04),
            ]),
            "Postma & Katz Table 1, Alonso Fig. 4: three cathedrals, nave positions",
        ),
        notes: vec![
            "a nave 30 m high under a pointed vault rising 8 m more, between aisles 13 m high, open to them through arcades of ten pointed bays on piers 1.8 m square; transepts, a crossing on four piers, a choir and a polygonal apse vaulted flat at 30 m",
            "sources at the crossing on a platform behind the nave altar, receivers in the nave; wooden chairs (the wooden chairs row) in two banks of 24 rows over the east half of the nave, the row over their seating area and the hard row over the rest; carpet runners and rugs over 30 % of the nave floor, carpet on the crossing platform and over 45 % of the choir's floor",
            "a stone screen across the choir's entrance, choir stalls, the high altar, a raised pulpit under its sounding board, the organ on a west gallery and a font, as solids",
            "walls and vaults take the brick row, measured in churches (Meyer); dressed stone piers, arches and fittings the rough sandstone row, the clustered piers by depth (0.4 m)",
            "banners and hangings (velour) over 4–5 % of the walls and tapestries over 4 % (the carpet row, the nearest); tracery, ribs and window recesses by characteristic depth (0.6–0.8 m)",
            "the render ends at 10 s with a 0.5 s fade; metrics come from the uncapped render",
        ],
    })
}

/// The stone parish church class: five unoccupied churches.
fn church_range() -> Target {
    octaves([
        (3.09, 4.4),
        (3.32, 5.88),
        (3.31, 6.83),
        (3.22, 6.47),
        (2.73, 5.91),
        (2.16, 4.19),
    ])
}

pub fn timber_church() -> Result<Space, Error> {
    // The pews that were 60 % of this floor are now the pews below. The pews rows hold the floor
    // under their blocks (half the nave), so that is the hard row; around them the boards, with a
    // carpet runner up the centre aisle.
    let floor = surface(
        "nave floor",
        &[
            part(m::WOOD_FLOOR, 0.36, 0.0),
            part(m::HARD, 0.49, 0.0),
            part(m::CARPET, 0.15, 0.01),
        ],
    )?;
    let walls = surface(
        "walls",
        &[
            part(m::WOOD_LINING, 0.7, 0.1),
            part(m::GLASS, 0.2, 0.0),
            part(m::VELOUR, 0.1, 0.1),
        ],
    )?;
    let roof = surface("open timber roof", &[relief(m::WOOD_LINING, 1.0, 0.6)])?;
    let chancel = [
        surface("chancel floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?,
        surface("boarded chancel ceiling", &[part(m::WOOD_LINING, 1.0, 0.1)])?,
        surface(
            "chancel walls",
            &[part(m::WOOD_LINING, 0.8, 0.1), part(m::GLASS, 0.2, 0.0)],
        )?,
    ];
    // The plan: a nave 26 by 12 m with walls 6.5 m high under a gabled roof open to its ridge
    // 5 m above them, and a lower, narrower chancel with a boarded ceiling off its east (−x) end.
    let shell = Room::stepped_regions(&[
        Region {
            plan: vec![
                (0.0, 0.0),
                (26.0, 0.0),
                (26.0, 12.0),
                (0.0, 12.0),
                (0.0, 9.0),
                (0.0, 3.0),
            ],
            materials: [floor, roof, walls],
            height: 6.5,
        },
        Region {
            plan: vec![(-5.0, 3.0), (0.0, 3.0), (0.0, 9.0), (-5.0, 9.0)],
            materials: chancel,
            height: 5.5,
        },
    ])?;
    let room = vaulted(shell, 1, 2, (13.0, 6.0), &[(1.0, 0.0, 5.0)])?;
    let timber = surface("tie beams and collars", &[part(m::PARQUET, 1.0, 0.0)])?;
    let joinery = surface(
        "pulpit, gallery front and organ case",
        &[part(m::WOOD_LINING, 1.0, 0.0)],
    )?;
    let solid_wood = surface("altar rail", &[part(m::PARQUET, 1.0, 0.0)])?;
    let gallery = surface("gallery floor", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let altar = surface("altar and font", &[part(m::HARD, 1.0, 0.0)])?;
    // Seventeen pews a side of a 1.6 m centre aisle facing the chancel, the front nine cushioned
    // (the medium upholstered seats row) and the back eight plain; the listeners sit in the aisle.
    let mut solids = Vec::new();
    for y in [(0.5, 5.3), (6.9, 11.5)] {
        solids.extend(pew_rows(
            "cushioned pews",
            m::MEDIUM_SEATS,
            (5.0, -1.0),
            9,
            0.95,
            y,
        )?);
        solids.extend(pew_rows("pews", m::PEWS, (13.55, -1.0), 8, 0.95, y)?);
    }
    // Five trusses: a tie beam across at the wall head and a collar higher up.
    for x in [3.5, 8.0, 12.5, 17.0, 21.5] {
        solids.push(block((x, x + 0.3), (0.05, 11.95), (5.9, 6.2), &timber));
        solids.push(block((x, x + 0.3), (3.4, 8.6), (9.0, 9.3), &timber));
    }
    solids.extend([
        // The chancel two steps up, reaching into the nave, with the altar and the rail on it.
        platform((-4.95, 1.5), (3.05, 8.95), (0.03, 0.33), m::WOOD_FLOOR)?,
        block((-4.9, -4.1), (5.0, 7.0), (0.38, 1.25), &altar),
        block((0.9, 1.2), (3.1, 5.5), (0.38, 1.1), &solid_wood),
        block((0.9, 1.2), (6.5, 8.9), (0.38, 1.1), &solid_wood),
        // A pulpit and the font in the front corners of the nave.
        block((1.8, 2.8), (9.5, 10.5), (0.05, 2.2), &joinery),
        block((1.8, 2.5), (1.0, 1.7), (0.05, 0.95), &altar),
        // A west gallery across the nave with its front and the organ case on it.
        block((23.0, 25.95), (0.05, 11.95), (2.8, 3.1), &gallery),
        block((23.0, 23.2), (0.05, 11.95), (3.15, 4.1), &joinery),
        block((24.6, 25.8), (4.0, 8.0), (3.15, 5.8), &joinery),
    ]);
    Ok(space(
        room.with_solids(&solids)?,
        (
            sources(v(3.0, 6.0, 1.6), v(3.0, 4.5, 1.6), v(3.0, 7.5, 1.6)),
            positions(v(10.0, 5.6, 1.2), v(22.0, 6.6, 1.2)),
        ),
        4.0,
        "unoccupied pews, half of them cushioned",
        reported(
            Decay::T30,
            mid((1.4, 2.0)),
            "estimate: a timber church, near the worship design target of 1.5–2.2 s (research notes §14)",
        ),
        vec![
            "a gabled nave in wood, the roof open to its ridge (0.6 m), with five trusses (tie beams and collars) as solids, and a lower chancel with a boarded ceiling",
            "34 pews in two banks as solids, the front nine rows cushioned (the medium upholstered seats row) and the rest plain; each seating row over its bank's floor area, about a third of the pews' faces, the hard row over the rest and under the banks",
            "a chancel platform two steps up with the altar and a rail, a pulpit, a font, and a west gallery with its front and the organ case, as solids; a carpet runner, hangings velour",
        ],
    ))
}

pub fn baroque_church() -> Result<Space, Error> {
    // Altars, confessionals, the pulpit and the organ were part of the walls' wood lining; they are
    // solids now, so the walls keep their stucco, large windows, panelled dado and hangings.
    let chapels = || -> Result<[Material; 3], Error> {
        Ok([
            surface("chapel floor", &[part(m::TILE, 1.0, 0.0)])?,
            surface("chapel vaults", &[relief(m::PLASTER, 1.0, 1.0)])?,
            surface(
                "chapel walls",
                &[
                    relief(m::PLASTER, 0.6, 1.0),
                    relief(m::GLASS, 0.25, 0.3),
                    relief(m::WOOD_LINING, 0.15, 0.5),
                ],
            )?,
        ])
    };
    let [chapel_floor, chapel_vault, chapel_walls] = chapels()?;
    let [north_floor, north_vault, north_walls] = chapels()?;
    let nave = [
        surface("nave floor", &[part(m::TILE, 1.0, 0.0)])?,
        surface("painted vault", &[relief(m::PLASTER, 1.0, 1.2)])?,
        surface(
            "nave walls",
            &[
                relief(m::PLASTER, 0.64, 1.0),
                relief(m::GLASS, 0.2, 0.3),
                relief(m::WOOD_LINING, 0.08, 0.5),
                part(m::VELOUR, 0.08, 0.1),
            ],
        )?,
    ];
    let chancel = [
        surface("chancel floor", &[part(m::TILE, 1.0, 0.0)])?,
        surface("chancel vault", &[relief(m::PLASTER, 1.0, 1.2)])?,
        surface(
            "chancel walls",
            &[
                relief(m::PLASTER, 0.7, 1.2),
                relief(m::GLASS, 0.1, 0.3),
                relief(m::WOOD_LINING, 0.2, 1.0),
            ],
        )?,
    ];
    // The plan: a wall-pillar church. A nave 16 m wide whose walls rise 17 m to a barrel vault 6 m
    // high, side chapels 10 m high between the wall piers, and a narrower chancel 14 m high.
    let rectangle =
        |x0: f64, x1: f64, y0: f64, y1: f64| vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    let shell = Room::stepped_regions(&[
        Region {
            plan: vec![
                (0.0, 5.0),
                (40.0, 5.0),
                (40.0, 21.0),
                (0.0, 21.0),
                (0.0, 19.0),
                (0.0, 7.0),
            ],
            materials: nave,
            height: 17.0,
        },
        Region {
            plan: rectangle(0.0, 40.0, 0.0, 5.0),
            materials: [chapel_floor, chapel_vault, chapel_walls],
            height: 10.0,
        },
        Region {
            plan: rectangle(0.0, 40.0, 21.0, 26.0),
            materials: [north_floor, north_vault, north_walls],
            height: 10.0,
        },
        Region {
            plan: rectangle(-12.0, 0.0, 7.0, 19.0),
            materials: chancel,
            height: 14.0,
        },
    ])?;
    let room = vaulted(shell, 1, 2, (20.0, 13.0), &barrel_rings(4, 8.0, 6.0))?;
    let stucco = surface("wall piers and arches", &[part(m::PLASTER, 1.0, 0.3)])?;
    let altar = surface(
        "altars and retables",
        &[part(m::WOOD_LINING, 0.4, 0.3), part(m::PLASTER, 0.6, 0.3)],
    )?;
    let joinery = surface(
        "pulpit, rail, confessionals and gallery front",
        &[part(m::WOOD_LINING, 1.0, 0.0)],
    )?;
    let gallery = surface(
        "organ gallery",
        &[part(m::WOOD_FLOOR, 0.5, 0.0), part(m::PLASTER, 0.5, 0.0)],
    )?;
    let organ = surface(
        "organ",
        &[part(m::WOOD_LINING, 0.5, 0.0), part(m::HARD, 0.5, 0.5)],
    )?;
    // Each side: five round arches on the wall piers' faces into the chapels, springing at 6.5 m,
    // and the four piers between the chapels running back to the outer wall.
    let mut solids = Vec::new();
    let bay = (39.9 - 1.6) / 5.0;
    for (front, back) in [((4.6, 5.6), (0.05, 4.55)), ((20.4, 21.4), (21.45, 25.95))] {
        solids.push(arcade(
            (0.05, 39.95),
            (6, 1.6),
            (0.05, 6.5, 9.95),
            (3, false),
            front,
            &stucco,
        ));
        for i in 1..5 {
            let x = 0.05 + bay * i as f64;
            solids.push(block((x, x + 1.6), back, (0.05, 9.95), &stucco));
        }
    }
    // Two banks of twenty pews either side of a 1 m centre aisle, facing the chancel.
    for y in [(6.0, 12.5), (13.5, 20.0)] {
        solids.push(pew_bank("pews", m::PEWS, (4.0, -1.0), 20, 0.95, y)?);
    }
    solids.extend([
        // The chancel three steps up, reaching into the nave: the high altar before its retable,
        // and the communion rail across the step.
        platform((-11.95, 1.0), (7.05, 18.95), (0.03, 0.48), m::TILE)?,
        block((-10.5, -9.0), (11.0, 15.0), (0.53, 1.5), &altar),
        block((-11.9, -11.0), (9.5, 16.5), (0.53, 12.0), &altar),
        block((0.6, 0.9), (7.1, 12.4), (0.53, 1.4), &joinery),
        block((0.6, 0.9), (13.6, 18.9), (0.53, 1.4), &joinery),
        // A pulpit on a north wall pier under its sounding board.
        block((22.0, 23.4), (19.3, 20.3), (3.0, 4.6), &joinery),
        block((21.8, 23.6), (19.1, 20.35), (6.0, 6.4), &joinery),
        // Side altars against the outer walls of the four chapels nearest the chancel, and a
        // confessional in each of the next two.
        block((3.2, 6.2), (0.1, 1.0), (0.05, 6.0), &altar),
        block((10.9, 13.9), (0.1, 1.0), (0.05, 6.0), &altar),
        block((3.2, 6.2), (25.0, 25.9), (0.05, 6.0), &altar),
        block((10.9, 13.9), (25.0, 25.9), (0.05, 6.0), &altar),
        block((18.5, 21.0), (0.1, 1.1), (0.05, 2.6), &joinery),
        block((18.5, 21.0), (24.9, 25.9), (0.05, 2.6), &joinery),
        // The organ gallery across the west end, its front and the organ case.
        block((36.0, 39.95), (5.7, 20.3), (7.0, 7.5), &gallery),
        block((36.0, 36.25), (5.7, 20.3), (7.55, 8.6), &joinery),
        block((37.0, 39.7), (8.0, 18.0), (7.55, 15.5), &organ),
    ]);
    Ok(space(
        room.with_solids(&solids)?,
        (
            sources(v(-2.0, 13.0, 1.7), v(-2.0, 10.0, 1.7), v(-2.0, 16.0, 1.7)),
            positions(v(14.0, 12.4, 1.5), v(34.0, 14.0, 1.5)),
        ),
        10.0,
        "unoccupied pews",
        reported(
            Decay::T30,
            church_range(),
            "Desarnaulds Table 3, Alberdi 2021, Iannace: five unoccupied churches (those with a stated volume 4,800–9,100 m³), a smaller class",
        ),
        vec![
            "a wall-pillar church: a nave 16 m wide under a barrel vault (four facets a side, crown 23 m), open through round arches on the wall piers' faces to side chapels 10 m high, the piers between the chapels running back to the outer walls; a narrower chancel 14 m high",
            "forty pews in two banks as solids, the pews row over their seating area and the hard row over the rest",
            "the chancel three steps up with the high altar before a retable 11 m high and the communion rail; a pulpit under its sounding board; side altars and confessionals in the chapels; an organ gallery across the west end with its front and the organ case, as solids",
            "stucco, painted vaults and mouldings by depth (0.3–1.2 m); large clear windows over 20–25 % of the walls, a panelled dado and choir panelling as the wood lining row, hangings velour; marble floors are the glazed tile row",
            "the render ends at 10 s with a 0.5 s fade; metrics come from the uncapped render",
        ],
    ))
}

pub fn romanesque_church() -> Result<Space, Error> {
    let aisles = || -> Result<[Material; 3], Error> {
        Ok([
            surface("aisle floor", &[part(m::SANDSTONE, 1.0, 0.0)])?,
            surface("aisle vaults", &[relief(m::SANDSTONE, 1.0, 1.0)])?,
            surface(
                "aisle walls",
                &[
                    relief(m::SANDSTONE, 0.86, 0.6),
                    relief(m::LEADED_GLAZING, 0.14, 0.3),
                ],
            )?,
        ])
    };
    let [south_floor, south_vault, south_walls] = aisles()?;
    let [north_floor, north_vault, north_walls] = aisles()?;
    // The pews that were 55 % of this floor are now the pew banks below.
    let nave = [
        surface("nave floor", &[part(m::SANDSTONE, 1.0, 0.0)])?,
        surface("barrel vault", &[relief(m::SANDSTONE, 1.0, 1.0)])?,
        surface(
            "clerestory",
            &[
                relief(m::SANDSTONE, 0.76, 0.6),
                relief(m::LEADED_GLAZING, 0.14, 0.3),
                part(m::WOOD_LINING, 0.05, 0.0),
                part(m::VELOUR, 0.05, 0.1),
            ],
        )?,
    ];
    let stone = || -> Result<[Material; 3], Error> {
        Ok([
            surface("chancel floor", &[part(m::SANDSTONE, 1.0, 0.0)])?,
            surface("chancel vault", &[relief(m::SANDSTONE, 1.0, 1.0)])?,
            surface(
                "chancel walls",
                &[
                    relief(m::SANDSTONE, 0.86, 0.6),
                    relief(m::LEADED_GLAZING, 0.14, 0.3),
                ],
            )?,
        ])
    };
    let portal = [
        surface("portal floor", &[part(m::SANDSTONE, 1.0, 0.0)])?,
        surface("portal vault", &[part(m::SANDSTONE, 1.0, 0.3)])?,
        surface(
            "west doors and jambs",
            &[
                part(m::WOOD_LINING, 0.55, 0.0),
                relief(m::SANDSTONE, 0.45, 0.3),
            ],
        )?,
    ];
    // The plan: a nave 10 m wide whose walls rise 12.5 m to a round barrel vault, between aisles
    // 7 m high open to it through the arcades; a narrower chancel 11 m high ending in a half-
    // octagon apse 9 m high at the east (−x) end, and a deep west portal.
    let rectangle =
        |x0: f64, x1: f64, y0: f64, y1: f64| vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    let (r, c) = (3.5, (-8.0, 10.0));
    let apse: Vec<(f64, f64)> = (0..5)
        .map(|k| {
            let a = 0.5 * PI + 0.25 * PI * k as f64;
            (c.0 + r * a.cos(), c.1 + r * a.sin())
        })
        .collect();
    let shell = Room::stepped_regions(&[
        Region {
            plan: vec![
                (0.0, 5.0),
                (36.0, 5.0),
                (36.0, 8.5),
                (36.0, 11.5),
                (36.0, 15.0),
                (0.0, 15.0),
                (0.0, 13.5),
                (0.0, 6.5),
            ],
            materials: nave,
            height: 12.5,
        },
        Region {
            plan: rectangle(0.0, 36.0, 0.0, 5.0),
            materials: [south_floor, south_vault, south_walls],
            height: 7.0,
        },
        Region {
            plan: rectangle(0.0, 36.0, 15.0, 20.0),
            materials: [north_floor, north_vault, north_walls],
            height: 7.0,
        },
        Region {
            plan: rectangle(-8.0, 0.0, 6.5, 13.5),
            materials: stone()?,
            height: 11.0,
        },
        Region {
            plan: apse,
            materials: stone()?,
            height: 9.0,
        },
        Region {
            plan: rectangle(36.0, 37.2, 8.5, 11.5),
            materials: portal,
            height: 4.5,
        },
    ])?;
    let room = vaulted(shell, 1, 2, (18.0, 10.0), &barrel_rings(4, 5.0, 5.0))?;
    let masonry = surface("piers and arcades", &[part(m::SANDSTONE, 1.0, 0.1)])?;
    let carved = surface("altar and font", &[part(m::SANDSTONE, 1.0, 0.0)])?;
    let joinery = surface(
        "pulpit and gallery front",
        &[part(m::WOOD_LINING, 1.0, 0.0)],
    )?;
    let gallery = surface("west gallery", &[part(m::WOOD_FLOOR, 1.0, 0.0)])?;
    let organ = surface(
        "organ",
        &[part(m::WOOD_LINING, 0.5, 0.0), part(m::HARD, 0.5, 0.5)],
    )?;
    // Six round-arched bays a side on piers 1.4 m square, springing at 4 m, the last pier a respond
    // against each end wall.
    let mut solids = Vec::new();
    for y in [(4.3, 5.7), (14.3, 15.7)] {
        solids.push(arcade(
            (0.05, 35.95),
            (7, 1.4),
            (0.05, 4.0, 6.95),
            (3, false),
            y,
            &masonry,
        ));
    }
    // Two banks of eighteen pews either side of a 1 m centre aisle, facing the chancel, each on a
    // timber pew platform over a cavity.
    for y in [(5.8, 9.5), (10.5, 14.2)] {
        solids.extend(pew_rows("pews", m::PEWS, (3.0, -1.0), 18, 0.95, y)?);
        solids.push(platform((2.7, 20.0), y, (0.03, 0.08), m::WOOD_FLOOR)?);
    }
    let stalls = {
        let hard = block((-6.5, -3.0), (6.6, 7.4), (0.38, 1.3), &carved);
        pew_surface("choir stalls", m::PEWS, seating_share(&hard, 3.5 * 0.8))?
    };
    solids.extend([
        // The chancel two steps up, choir stalls facing each other on it, and the altar at the
        // mouth of the apse.
        platform((-7.95, 0.8), (6.55, 13.45), (0.03, 0.33), m::SANDSTONE)?,
        block((-6.5, -3.0), (6.6, 7.4), (0.38, 1.3), &stalls),
        block((-6.5, -3.0), (12.6, 13.4), (0.38, 1.3), &stalls),
        block((-9.3, -8.3), (9.0, 11.0), (0.05, 1.4), &carved),
        // A pulpit by the chancel step and the font by the west portal, under a timber gallery
        // across the west end of the nave with its front and the organ case.
        block((1.5, 2.5), (13.3, 14.2), (0.05, 2.2), &joinery),
        block((33.5, 34.3), (6.0, 6.8), (0.05, 1.0), &carved),
        block((32.0, 35.95), (5.8, 14.2), (3.6, 3.9), &gallery),
        block((32.0, 32.2), (5.8, 14.2), (3.95, 4.9), &joinery),
        block((33.5, 35.5), (7.5, 12.5), (3.95, 9.0), &organ),
    ]);
    Ok(space(
        room.with_solids(&solids)?,
        (
            sources(v(-2.0, 10.0, 1.7), v(-2.0, 7.5, 1.7), v(-2.0, 12.5, 1.7)),
            positions(v(10.0, 9.5, 1.5), v(30.0, 10.6, 1.5)),
        ),
        11.0,
        "unoccupied pews",
        reported(
            Decay::T30,
            church_range(),
            "Desarnaulds Table 3, Alberdi 2021, Iannace: five unoccupied churches (those with a stated volume 4,800–9,100 m³)",
        ),
        vec![
            "a nave 10 m wide under a round barrel vault (four facets a side, crown 17.5 m) between groin-vaulted aisles 7 m high, open to them through arcades of six round arches on piers 1.4 m square; a chancel 11 m high and a half-octagon apse 9 m high; a deep west portal",
            "36 pews in two banks as solids, the pews row over their seating area and the hard row over the rest, on timber pew platforms (the wood floor row over their top)",
            "the chancel two steps up with choir stalls, the altar on a step in the apse, a pulpit, a font, and a west gallery with its front and the organ case, as solids",
            "small leaded windows over 14 % of the walls; oak west doors in a deep portal",
            "thick stone throughout, the sandstone row; vaults, mouldings and window recesses by characteristic depth (0.3–1.0 m)",
        ],
    ))
}

pub fn basilica() -> Result<Space, Error> {
    let aisles = || -> Result<[Material; 3], Error> {
        Ok([
            surface("aisle floor", &[part(m::TILE, 1.0, 0.0)])?,
            surface("aisle ceiling", &[relief(m::PLASTER, 1.0, 1.0)])?,
            surface(
                "aisle walls",
                &[
                    relief(m::BRICK, 0.6, 0.8),
                    relief(m::PLASTER, 0.25, 0.8),
                    relief(m::GLASS, 0.15, 0.3),
                ],
            )?,
        ])
    };
    let [south_floor, south_ceiling, south_walls] = aisles()?;
    let [north_floor, north_ceiling, north_walls] = aisles()?;
    let nave = [
        surface(
            "nave floor",
            &[part(m::TILE, 0.78, 0.0), part(m::CARPET, 0.22, 0.01)],
        )?,
        surface("coffered ceiling", &[relief(m::WOOD_LINING, 1.0, 1.2)])?,
        // The colonnades that gave these walls their 1.5 m depth are solids now.
        surface(
            "clerestory and triumphal arch",
            &[
                relief(m::BRICK, 0.45, 0.6),
                relief(m::PLASTER, 0.25, 0.6),
                relief(m::GLASS, 0.20, 0.3),
                part(m::VELOUR, 0.10, 0.1),
            ],
        )?,
    ];
    let apse = [
        surface("apse floor", &[part(m::TILE, 1.0, 0.0)])?,
        surface("apse vault", &[relief(m::PLASTER, 1.0, 1.0)])?,
        surface(
            "apse walls",
            &[relief(m::BRICK, 0.7, 1.0), relief(m::PLASTER, 0.3, 1.0)],
        )?,
    ];
    // The plan: a nave 24 m wide and 24 m high under a flat coffered ceiling between aisles 10 m
    // wide and 12 m high, ending at the east (−x) in a triumphal arch and a semicircular apse
    // (half a twelve-sided polygon) 16 m high.
    let rectangle =
        |x0: f64, x1: f64, y0: f64, y1: f64| vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    let length = 76.0;
    let (r, c) = (11.0, (0.0, 22.0));
    let apse_plan: Vec<(f64, f64)> = (0..7)
        .map(|k| {
            let a = 0.5 * PI + PI / 6.0 * k as f64;
            (c.0 + r * a.cos(), c.1 + r * a.sin())
        })
        .collect();
    let room = Room::stepped_regions(&[
        Region {
            plan: vec![
                (0.0, 10.0),
                (length, 10.0),
                (length, 34.0),
                (0.0, 34.0),
                (0.0, 33.0),
                (0.0, 11.0),
            ],
            materials: nave,
            height: 24.0,
        },
        Region {
            plan: rectangle(0.0, length, 0.0, 10.0),
            materials: [south_floor, south_ceiling, south_walls],
            height: 12.0,
        },
        Region {
            plan: rectangle(0.0, length, 34.0, 44.0),
            materials: [north_floor, north_ceiling, north_walls],
            height: 12.0,
        },
        Region {
            plan: apse_plan,
            materials: apse,
            height: 16.0,
        },
    ])?;
    let colonnade = surface(
        "colonnades",
        &[part(m::TILE, 0.4, 0.1), part(m::PLASTER, 0.6, 0.1)],
    )?;
    let marble = surface(
        "presbytery, altars, baldachin and ambo",
        &[part(m::TILE, 1.0, 0.0)],
    )?;
    let organ = surface(
        "organ",
        &[part(m::WOOD_LINING, 0.5, 0.0), part(m::HARD, 0.5, 0.5)],
    )?;
    // Each side: eighteen marble columns 0.9 m square carrying a straight entablature at 8 m, the
    // wall above it rising to the aisle's ceiling; the end columns stand against the end walls.
    let (columns, width, (foot, spring, top)) = (18, 0.9, (0.05, 8.0, 11.95));
    let (x0, x1) = (0.05, length - 0.05);
    let pitch = (x1 - x0 - width) / (columns - 1) as f64;
    let mut section = vec![(x0, foot)];
    for i in 0..columns - 1 {
        let (left, right) = (x0 + pitch * i as f64 + width, x0 + pitch * (i + 1) as f64);
        section.extend([(left, foot), (left, spring), (right, spring), (right, foot)]);
    }
    section.extend([(x1, foot), (x1, top), (x0, top)]);
    let mut solids: Vec<Prism> = [(9.55, 10.45), (33.55, 34.45)]
        .into_iter()
        .map(|y| Prism {
            section: section.clone(),
            y,
            material: colonnade.clone(),
        })
        .collect();
    // Two banks of 24 pews either side of a 2 m centre aisle, facing the apse.
    for y in [(11.0, 21.0), (23.0, 33.0)] {
        solids.push(pew_bank("pews", m::PEWS, (6.0, -1.0), 24, 0.95, y)?);
    }
    solids.extend([
        // The presbytery three steps up across the apse's chord, the altar at its front under a
        // baldachin on four columns; the sources stand behind the altar.
        platform((-5.4, 4.0), (12.8, 31.2), (0.03, 0.48), m::TILE)?,
        block((0.5, 2.5), (20.5, 23.5), (0.53, 1.53), &marble),
        block((-0.2, 0.3), (19.4, 19.9), (0.53, 7.0), &marble),
        block((-0.2, 0.3), (24.1, 24.6), (0.53, 7.0), &marble),
        block((2.7, 3.2), (19.4, 19.9), (0.53, 7.0), &marble),
        block((2.7, 3.2), (24.1, 24.6), (0.53, 7.0), &marble),
        block((-0.4, 3.4), (19.2, 24.8), (7.1, 8.4), &marble),
        // A raised marble ambo by the presbytery, side altars at the east ends of the aisles and
        // the organ against the north aisle's wall.
        block((4.3, 5.5), (31.5, 32.8), (0.05, 2.5), &marble),
        block((0.1, 1.0), (3.5, 6.5), (0.05, 1.0), &marble),
        block((0.1, 1.0), (37.5, 40.5), (0.05, 1.0), &marble),
        block((3.0, 9.0), (41.5, 43.9), (0.05, 9.0), &organ),
    ]);
    Ok(space(
        room.with_solids(&solids)?,
        (
            sources(v(-4.0, 22.0, 1.8), v(-4.0, 18.0, 1.8), v(-4.0, 26.0, 1.8)),
            positions(v(18.0, 21.0, 1.5), v(58.0, 23.5, 1.5)),
        ),
        12.0,
        "unoccupied pews",
        reported(
            Decay::T30,
            octaves([
                (5.8, 7.1),
                (5.7, 8.41),
                (5.2, 7.38),
                (4.4, 6.08),
                (3.6, 4.61),
                (2.7, 3.04),
            ]),
            "Postma & Katz Table 1, Alonso Fig. 4: three cathedrals, a neighbour class",
        ),
        vec![
            "an early Christian basilica: a brick nave 24 m wide and 24 m high under a coffered timber ceiling, between aisles 12 m high open to it through colonnades of eighteen marble columns (square shafts) carrying a straight entablature; a triumphal arch and a semicircular apse 16 m high",
            "48 pews in two banks as solids, the pews row over their seating area and the hard row over the rest; carpet runners over 22 % of the nave floor",
            "the presbytery three steps up across the apse's chord with the altar under a baldachin on four columns, the sources behind it; a marble ambo, side altars and the organ in the north aisle, as solids",
            "walls and apse brick and plaster with relief by depth (0.6–1.0 m), clerestory windows over 20 % of the high walls, hangings velour; the coffers timber throughout (1.2 m deep); marble floors and fittings are the glazed tile row",
            "the render ends at 10 s with a 0.5 s fade; metrics come from the uncapped render",
        ],
    ))
}

pub fn domed_church() -> Result<Space, Error> {
    // The pews that were 60 % of this floor are now the pew banks below; the floor under them is
    // marble like the rest.
    let floor = || {
        surface(
            "floor",
            &[part(m::TILE, 0.9, 0.0), part(m::CARPET, 0.1, 0.01)],
        )
    };
    // Altars, the pulpit and the organ that were the walls' depth and wood lining are solids now.
    let walls = || {
        surface(
            "walls",
            &[
                relief(m::PLASTER, 0.5, 0.6),
                relief(m::GLASS, 0.15, 0.3),
                relief(m::SANDSTONE, 0.2, 0.6),
                relief(m::WOOD_LINING, 0.07, 0.5),
                part(m::VELOUR, 0.08, 0.1),
            ],
        )
    };
    let vault = || surface("arm vaults", &[relief(m::PLASTER, 1.0, 1.0)]);
    let dome = surface(
        "dome",
        &[relief(m::PLASTER, 0.8, 0.3), relief(m::GLASS, 0.2, 0.3)],
    )?;
    // The plan: a Greek cross. A central octagon 24 m across its flats, whose walls rise 21 m to a
    // dome rising 12 m more, and four arms as wide as its sides and 15 m high: the sanctuary to the
    // west (−x), the entrance with the organ gallery to the east, side chapels north and south.
    let c = (16.0, 16.0);
    let corner = |k: usize| {
        let a = PI / 8.0 + PI / 4.0 * (k % 8) as f64;
        let r = 12.0 / (PI / 8.0).cos();
        (c.0 + r * a.cos(), c.1 + r * a.sin())
    };
    let arm = |(a, b): ((f64, f64), (f64, f64)), (dx, dy): (f64, f64)| {
        vec![a, b, (b.0 + dx, b.1 + dy), (a.0 + dx, a.1 + dy)]
    };
    let region = |plan, materials, height| Region {
        plan,
        materials,
        height,
    };
    let shell = Room::stepped_regions(&[
        region(
            (0..8).map(corner).collect(),
            [floor()?, dome, walls()?],
            21.0,
        ),
        region(
            arm((corner(4), corner(3)), (-10.0, 0.0)),
            [floor()?, vault()?, walls()?],
            15.0,
        ),
        region(
            arm((corner(0), corner(7)), (9.0, 0.0)),
            [floor()?, vault()?, walls()?],
            15.0,
        ),
        region(
            arm((corner(2), corner(1)), (0.0, 9.0)),
            [floor()?, vault()?, walls()?],
            15.0,
        ),
        region(
            arm((corner(6), corner(5)), (0.0, -9.0)),
            [floor()?, vault()?, walls()?],
            15.0,
        ),
    ])?;
    let room = vaulted(shell, 1, 2, c, &dome_rings(4, 12.0))?;
    let altar = surface(
        "altars and retables",
        &[part(m::WOOD_LINING, 0.4, 0.3), part(m::PLASTER, 0.6, 0.3)],
    )?;
    let joinery = surface(
        "pulpit, rail and gallery front",
        &[part(m::WOOD_LINING, 1.0, 0.0)],
    )?;
    let gallery = surface(
        "organ gallery",
        &[part(m::WOOD_FLOOR, 0.5, 0.0), part(m::PLASTER, 0.5, 0.0)],
    )?;
    let organ = surface(
        "organ",
        &[part(m::WOOD_LINING, 0.5, 0.0), part(m::HARD, 0.5, 0.5)],
    )?;
    let font = surface("font", &[part(m::TILE, 1.0, 0.0)])?;
    // Two banks of eighteen pews under the dome either side of a 2 m centre aisle, facing the
    // sanctuary.
    let mut solids = Vec::new();
    for y in [(10.5, 15.0), (17.0, 21.5)] {
        solids.push(pew_bank("pews", m::PEWS, (9.0, -1.0), 18, 0.95, y)?);
    }
    solids.extend([
        // The sanctuary three steps up, reaching under the dome: the high altar before its
        // retable at the end of the west arm, the communion rail across the step.
        platform((-5.95, 7.5), (11.1, 20.9), (0.03, 0.48), m::TILE)?,
        block((-4.5, -3.0), (14.5, 17.5), (0.53, 1.5), &altar),
        block((-5.9, -5.2), (13.0, 19.0), (0.53, 10.0), &altar),
        block((7.7, 8.0), (11.2, 15.2), (0.05, 1.0), &joinery),
        block((7.7, 8.0), (16.8, 20.8), (0.05, 1.0), &joinery),
        // A pulpit on the north-west flat under its sounding board.
        block((8.0, 9.0), (23.0, 23.9), (1.2, 2.6), &joinery),
        block((7.8, 9.2), (22.8, 24.1), (4.0, 4.3), &joinery),
        // Side altars with their retables in the north and south arms.
        block((14.0, 18.0), (35.9, 36.9), (0.05, 5.0), &altar),
        block((14.0, 18.0), (-4.9, -3.9), (0.05, 5.0), &altar),
        // The organ gallery across the east arm, its front and the organ case; the font below.
        block((33.5, 36.95), (11.1, 20.9), (5.0, 5.4), &gallery),
        block((33.5, 33.7), (11.1, 20.9), (5.45, 6.4), &joinery),
        block((35.0, 36.8), (13.0, 19.0), (5.45, 12.0), &organ),
        block((29.0, 29.8), (19.5, 20.3), (0.05, 1.0), &font),
    ]);
    Ok(space(
        room.with_solids(&solids)?,
        (
            sources(v(6.0, 16.0, 1.7), v(6.0, 13.5, 1.7), v(6.0, 18.5, 1.7)),
            positions(v(15.0, 15.2, 1.5), v(25.5, 17.0, 1.5)),
        ),
        11.0,
        "unoccupied pews",
        reported(
            Decay::T30,
            church_range(),
            "Desarnaulds Table 3, Alberdi 2021, Iannace: five unoccupied churches (one under a dome) (those with a stated volume 4,800–9,100 m³), a smaller class",
        ),
        vec![
            "a Greek cross: a central octagon 24 m across whose walls rise 21 m to a dome of four rings rising 12 m more, windowed over a fifth; four arms as wide as its sides and 15 m high, the sanctuary in the west arm, side chapels north and south, the entrance east",
            "36 pews in two banks under the dome as solids, the pews row over their seating area and the hard row over the rest; carpet over a tenth of the marble floor",
            "the sanctuary three steps up with the high altar and its retable and the communion rail; a pulpit under its sounding board, side altars in the chapels, an organ gallery over the entrance with the organ case, and a font, as solids",
            "pilasters, niches and window recesses by depth (0.6 m), arm vaults by depth (1.0 m), the dome's coffers (0.3 m); hangings velour",
            "the near receiver stands under the dome, where it focuses",
        ],
    ))
}

pub fn concrete_church() -> Result<Space, Error> {
    let size = v(40.0, 24.0, 16.0);
    let walls = surface(
        "board-marked concrete",
        &[
            relief(m::HARD, 0.60, 0.2),
            part(m::BLOCK_COARSE, 0.10, 0.1),
            part(m::GLASS, 0.15, 0.0),
            relief(m::WOOD_LINING, 0.15, 0.3),
        ],
    )?;
    // The pew blocks that were most of this floor are now the pews below; between and around
    // them the floor is marble, with a carpet runner up the centre aisle.
    let floor = surface(
        "floor",
        &[part(m::TILE, 0.95, 0.0), part(m::CARPET, 0.05, 0.01)],
    )?;
    let ceiling = surface(
        "beamed roof",
        &[relief(m::HARD, 0.7, 0.8), relief(m::WOOD_LINING, 0.3, 0.8)],
    )?;
    let concrete = surface(
        "concrete frames, parapet and font",
        &[part(m::HARD, 1.0, 0.0)],
    )?;
    let sanctuary = surface(
        "sanctuary platform",
        &[part(m::TILE, 0.7, 0.0), part(m::CARPET, 0.3, 0.01)],
    )?;
    let stone = surface("altar", &[part(m::HARD, 1.0, 0.0)])?;
    let ambo = surface("ambo", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    let gallery = surface(
        "organ gallery",
        &[part(m::HARD, 0.6, 0.0), part(m::WOOD_FLOOR, 0.4, 0.0)],
    )?;
    let organ = surface(
        "organ",
        &[part(m::WOOD_LINING, 0.5, 0.0), part(m::HARD, 0.5, 0.5)],
    )?;
    // Two banks of 22 pews facing the sanctuary, a 2 m centre aisle and 1.5 m side aisles. The pews
    // row is per area of seating block, rows and the spaces between them (2 × 22 m × 9.5 m), so
    // the pews carry it over that area, about a third of their faces, and the hard row elsewhere.
    let (rows, pitch, first) = (22, 1.0, 9.0);
    let banks = [(1.5, 11.0), (13.0, 22.5)];
    let section = |x0: f64| ((x0, x0 + 0.45, x0 + 0.55), (0.1, 0.45, 0.95));
    let pew_faces = {
        let ((a, b, c), (z0, z1, z2)) = section(0.0);
        let perimeter = (c - a) + (z2 - z0) + (c - b) + (z2 - z1) + (b - a) + (z1 - z0);
        let area = (c - a) * (z1 - z0) + (c - b) * (z2 - z1);
        let length = banks[0].1 - banks[0].0;
        perimeter * length + 2.0 * area
    };
    let block_area = 2.0 * rows as f64 * pitch * (banks[0].1 - banks[0].0);
    let share = block_area / (2.0 * rows as f64 * pew_faces);
    let pew = surface(
        "pews",
        &[part(m::PEWS, share, 0.3), part(m::HARD, 1.0 - share, 0.0)],
    )?;
    let mut prisms = vec![
        // The sanctuary: a platform two steps up across the near end.
        Prism {
            section: vec![
                (0.3, 0.0),
                (6.6, 0.0),
                (6.6, 0.3),
                (6.0, 0.3),
                (6.0, 0.6),
                (0.3, 0.6),
            ],
            y: (2.0, 22.0),
            material: sanctuary,
        },
        block((2.6, 3.6), (11.0, 13.0), (0.62, 1.6), &stone),
        block((4.6, 5.2), (16.5, 17.1), (0.62, 1.8), &ambo),
        // The organ gallery across the far end: its slab, its parapet and the organ case on it.
        block((34.5, 39.7), (0.3, 23.7), (5.0, 5.4), &gallery),
        block((34.5, 34.7), (0.3, 23.7), (5.45, 6.5), &concrete),
        block((37.4, 39.6), (8.0, 16.0), (5.45, 12.0), &organ),
        // The font under the gallery, by the doors.
        block((36.5, 37.3), (11.6, 12.4), (0.05, 1.0), &concrete),
    ];
    // Concrete portal frames: piers on both long walls and beams across under the roof.
    prisms.extend(pilasters_and_ribs(
        size,
        Axis::X,
        (8.0, 33.5),
        6,
        (0.6, 0.5, (0.35, 14.8)),
        (6, (15.0, 15.7), 0.6),
        &concrete,
        &concrete,
    ));
    for i in 0..rows {
        let (x, z) = section(first + pitch * i as f64);
        for y in banks {
            prisms.push(seat_facing_minus_x(x, z, y, &pew));
        }
    }
    let room = Room::box_with_prisms(
        v(0.0, 0.0, 0.0),
        size,
        box_faces(&walls, floor, ceiling),
        &prisms,
    )?;
    Ok(space(
        room,
        layout(size),
        8.0,
        "unoccupied pews",
        reported(
            Decay::T30,
            church_range(),
            "Desarnaulds Table 3, Alberdi 2021, Iannace: five unoccupied churches (one brutalist) (those with a stated volume 4,800–9,100 m³), a smaller class",
        ),
        vec![
            "exposed concrete and coarse block under a beamed roof (0.8 m) with timber infill, a glazed strip; marble floor as the glazed tile row",
            "a sanctuary platform two steps up with a stone altar and a timber ambo; the sources stand at its foot",
            "44 pews in two banks as solids; the pews row over their seating blocks' area, about a third of their faces, the hard row over the rest",
            "six concrete portal frames (piers and roof beams), an organ gallery with a parapet and the organ case on it, a font beneath it, as solids",
        ],
    ))
}

pub fn crypt() -> Result<Space, Error> {
    let size = v(20.0, 11.0, 3.4);
    let walls = || {
        surface(
            "walls",
            &[part(m::SANDSTONE, 0.8, 0.6), part(m::BRICK, 0.2, 0.6)],
        )
    };
    let floor = || surface("floor", &[part(m::SANDSTONE, 1.0, 0.0)]);
    let vaults = || {
        surface(
            "groin vaults",
            &[part(m::SANDSTONE, 0.6, 1.0), part(m::BRICK, 0.4, 1.0)],
        )
    };
    // The plan: a hall crypt 20 m by 11 m under groin vaults springing at 3.4 m, with a small
    // apse (half an octagon) for its altar at the west (−x) end.
    let apse: Vec<(f64, f64)> = (0..5)
        .map(|k| {
            let a = 0.5 * PI + 0.25 * PI * k as f64;
            (1.7 * a.cos(), 5.5 + 1.7 * a.sin())
        })
        .collect();
    let room = Room::stepped_regions(&[
        Region {
            plan: vec![
                (0.0, 0.0),
                (size.x, 0.0),
                (size.x, size.y),
                (0.0, size.y),
                (0.0, 7.2),
                (0.0, 3.8),
            ],
            materials: [floor()?, vaults()?, walls()?],
            height: size.z,
        },
        Region {
            plan: apse,
            materials: [floor()?, vaults()?, walls()?],
            height: size.z,
        },
    ])?;
    let stone = surface("columns, arches and tombs", &[part(m::SANDSTONE, 1.0, 0.1)])?;
    // Two rows of six squat columns 0.5 m square, the end ones responds against the end walls,
    // carrying round arches that spring at 1.6 m, dividing the hall into three aisles; transverse
    // ribs under the vaults over each inner column.
    let mut solids = Vec::new();
    for y in [(3.25, 3.75), (7.25, 7.75)] {
        solids.push(arcade(
            (0.05, 19.95),
            (6, 0.5),
            (0.05, 1.6, 3.35),
            (3, false),
            y,
            &stone,
        ));
    }
    let bay = (19.9 - 0.5) / 5.0;
    for i in 1..5 {
        let x = 0.05 + bay * i as f64;
        for y in [(0.05, 3.2), (3.8, 7.2), (7.8, 10.95)] {
            solids.push(block((x, x + 0.5), y, (2.9, 3.35), &stone));
        }
    }
    solids.extend([
        // The altar in the apse and four tombs along the side aisles.
        block((-1.15, -0.35), (4.9, 6.1), (0.05, 1.0), &stone),
        block((6.0, 8.2), (0.6, 1.5), (0.05, 1.0), &stone),
        block((12.0, 14.2), (0.6, 1.5), (0.05, 1.0), &stone),
        block((6.0, 8.2), (9.5, 10.4), (0.05, 1.0), &stone),
        block((12.0, 14.2), (9.5, 10.4), (0.05, 1.0), &stone),
    ]);
    Ok(space(
        room.with_solids(&solids)?,
        layout(size),
        5.0,
        "empty",
        reported(
            Decay::T30,
            mid((2.0, 3.5)),
            "estimate: no published measurement",
        ),
        vec![
            "a hall crypt of three aisles divided by two rows of squat columns carrying round arches, transverse ribs over the inner columns, and a small apse with the altar, as geometry; the groin vaults' cells by characteristic depth (1.0 m), wall niches (0.6 m)",
            "stone and some brick throughout; four tombs along the side aisles as solids",
        ],
    ))
}

pub fn domed_mausoleum() -> Result<Space, Error> {
    let floor = || surface("marble floor", &[part(m::TILE, 1.0, 0.0)]);
    let walls = || {
        surface(
            "walls",
            &[
                part(m::TILE, 0.62, 0.0),
                relief(m::SANDSTONE, 0.35, 0.3),
                part(m::WOOD_LINING, 0.03, 0.0),
            ],
        )
    };
    let hoods = || {
        surface(
            "niche hoods",
            &[relief(m::SANDSTONE, 0.6, 0.6), part(m::TILE, 0.4, 0.0)],
        )
    };
    let dome = surface(
        "dome",
        &[part(m::SANDSTONE, 0.6, 0.1), part(m::TILE, 0.4, 0.0)],
    )?;
    // The plan: an octagon 18 m across its corners whose walls rise 13 m to a dome rising 11 m
    // more, with a niche 4 m wide, 1.5 m deep and 7 m high in each of its eight sides.
    let (c, r, width, depth) = ((9.0, 9.0), 9.0, 4.0, 1.5);
    let corner = |k: usize| {
        let a = PI / 8.0 + PI / 4.0 * (k % 8) as f64;
        (c.0 + r * a.cos(), c.1 + r * a.sin())
    };
    let mut plan = Vec::new();
    let mut niches = Vec::new();
    for k in 0..8 {
        let (p, q) = (corner(k), corner(k + 1));
        let side = ((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).sqrt();
        let u = ((q.0 - p.0) / side, (q.1 - p.1) / side);
        let n = (u.1, -u.0);
        let mid = (0.5 * (p.0 + q.0), 0.5 * (p.1 + q.1));
        let a = (mid.0 - 0.5 * width * u.0, mid.1 - 0.5 * width * u.1);
        let b = (mid.0 + 0.5 * width * u.0, mid.1 + 0.5 * width * u.1);
        plan.extend([p, a, b]);
        niches.push(Region {
            plan: vec![
                b,
                a,
                (a.0 + depth * n.0, a.1 + depth * n.1),
                (b.0 + depth * n.0, b.1 + depth * n.1),
            ],
            materials: [floor()?, hoods()?, walls()?],
            height: 7.0,
        });
    }
    let mut regions = vec![Region {
        plan,
        materials: [floor()?, dome, walls()?],
        height: 13.0,
    }];
    regions.extend(niches);
    let room = vaulted(
        Room::stepped_regions(&regions)?,
        1,
        2,
        c,
        &dome_rings(4, 11.0),
    )?;
    let marble = surface("cenotaph", &[part(m::TILE, 1.0, 0.0)])?;
    let solids = [
        // The cenotaph on a low marble plinth, just east of the centre.
        platform((7.8, 11.2), (7.6, 10.4), (0.03, 0.33), m::TILE)?,
        block((8.6, 10.4), (8.4, 9.6), (0.38, 1.2), &marble),
    ];
    Ok(space(
        room.with_solids(&solids)?,
        (
            sources(v(3.5, 9.0, 1.6), v(3.5, 7.5, 1.6), v(3.5, 10.5, 1.6)),
            positions(v(8.0, 8.7, 1.5), v(14.0, 9.8, 1.5)),
        ),
        28.0,
        "empty",
        reported(
            Decay::T30,
            mid((15.0, 15.0)),
            "survey row 19: a domed mausoleum's 15 s door-slam decay, a record claim, not a measurement",
        ),
        vec![
            "an octagon of marble and stone walls 13 m high under a dome of four rings rising 11 m more, a niche 1.5 m deep under a carved hood in each of its eight sides",
            "a marble cenotaph on a low plinth near the centre, as solids",
            "marble is the glazed tile row; the doors (3 % of the walls) wood lining",
            "the render ends at 10 s with a 0.5 s fade; metrics come from the uncapped render",
        ],
    ))
}

pub fn domed_prayer_hall() -> Result<Space, Error> {
    let floor = surface("carpet", &[part(m::CARPET_ON_PAD, 1.0, 0.01)])?;
    let walls = surface(
        "walls",
        &[
            relief(m::PLASTER, 0.38, 0.5),
            part(m::TILE, 0.20, 0.0),
            part(m::GLASS, 0.20, 0.0),
            part(m::WOOD_LINING, 0.08, 0.0),
            part(m::CURTAIN, 0.14, 0.2),
        ],
    )?;
    let dome = surface(
        "dome",
        &[relief(m::PLASTER, 0.85, 0.2), relief(m::GLASS, 0.15, 0.2)],
    )?;
    let marble = surface("mihrab, minbar and columns", &[relief(m::TILE, 1.0, 0.3)])?;
    let parapet = surface("gallery parapet", &[part(m::WOOD_LINING, 1.0, 0.0)])?;
    // The mihrab: a niche in a marble frame standing proud of the qibla wall, the flat side at the
    // west (−x), under a carved hood.
    let mut solids = vec![
        block((0.6, 1.6), (13.5, 14.2), (0.05, 4.2), &marble),
        block((0.6, 1.6), (15.8, 16.5), (0.05, 4.2), &marble),
        block((0.6, 1.6), (13.5, 16.5), (4.25, 5.2), &marble),
    ];
    // The minbar right of the mihrab: a straight stair of eight steps rising toward the qibla wall
    // to a platform under its pointed canopy.
    let mut stair = vec![(0.6, 0.05), (6.0, 0.05)];
    for k in 1..=8 {
        let (x, z) = (6.0 - 0.6 * (k - 1) as f64, 0.05 + 0.3 * k as f64);
        stair.extend([(x, z), (x - 0.6, z)]);
    }
    stair.extend([(1.2, 4.8), (0.9, 5.6), (0.6, 4.8)]);
    solids.push(Prism {
        section: stair,
        y: (18.0, 18.8),
        material: marble.clone(),
    });
    // A carpeted gallery across the back on three marble columns, behind a timber parapet.
    for y in [11.5, 15.0, 18.5] {
        solids.push(block(
            (26.1, 26.7),
            (y - 0.3, y + 0.3),
            (0.05, 3.95),
            &marble,
        ));
    }
    solids.extend([
        platform((26.0, 29.0), (10.6, 19.4), (4.0, 4.35), m::CARPET_ON_PAD)?,
        block((26.0, 26.2), (10.6, 19.4), (4.4, 5.3), &parapet),
    ]);
    Ok(space(
        domed(12, 15.0, (12.0, 9.0), 5, [floor, walls, dome])?.with_solids(&solids)?,
        (
            sources(v(5.0, 15.0, 1.7), v(5.0, 12.5, 1.7), v(5.0, 17.5, 1.7)),
            positions(v(14.0, 14.3, 1.5), v(24.5, 16.2, 1.5)),
        ),
        9.0,
        "empty, carpeted throughout",
        reported(
            Decay::T30,
            mid((1.8, 2.8)),
            "estimate: a carpeted hall under a dome, no published measurement",
        ),
        vec![
            "twelve walls 12 m high under a shallow dome with windows; the whole floor carpeted on underlay, no seating; tiles and windows each over a fifth of the walls, curtains over 14 %, timber doors and shutters over 8 %",
            "the mihrab a niche in a marble frame under a carved hood on the qibla wall, a marble minbar right of it, eight steps up to its canopy, and a carpeted gallery across the back on three marble columns behind a timber parapet, as solids; carving by depth (0.3 m)",
        ],
    ))
}

pub fn vaulted_refectory() -> Result<Space, Error> {
    // The tables and benches that were 30 % of this floor are now the solids below.
    let floor = surface("floor", &[part(m::SANDSTONE, 1.0, 0.0)])?;
    let walls = surface(
        "walls",
        &[
            relief(m::PLASTER, 0.30, 0.3),
            relief(m::SANDSTONE, 0.20, 0.3),
            part(m::GLASS, 0.15, 0.0),
            part(m::WOOD_LINING, 0.25, 0.1),
            part(m::VELOUR, 0.10, 0.1),
        ],
    )?;
    let vault = surface(
        "barrel vault",
        &[relief(m::PLASTER, 0.6, 0.2), relief(m::SANDSTONE, 0.4, 0.2)],
    )?;
    let bay = [
        surface("pulpit bay floor", &[part(m::SANDSTONE, 1.0, 0.0)])?,
        surface("pulpit bay vault", &[relief(m::SANDSTONE, 1.0, 0.3)])?,
        surface("pulpit bay walls", &[relief(m::SANDSTONE, 1.0, 0.3)])?,
    ];
    // The plan: a hall 36 m by 12 m whose walls rise 7 m to a round barrel vault of eight facets,
    // the reader's pulpit in a bay in the south wall.
    let shell = Room::stepped_regions(&[
        Region {
            plan: vec![
                (0.0, 0.0),
                (16.5, 0.0),
                (19.5, 0.0),
                (36.0, 0.0),
                (36.0, 12.0),
                (0.0, 12.0),
            ],
            materials: [floor, vault, walls],
            height: 7.0,
        },
        Region {
            plan: vec![(16.5, -1.2), (19.5, -1.2), (19.5, 0.0), (16.5, 0.0)],
            materials: bay,
            height: 5.0,
        },
    ])?;
    let room = vaulted(shell, 1, 2, (18.0, 6.0), &barrel_rings(4, 6.0, 6.0))?;
    let boards = surface("tables, dais and pulpit", &[part(m::PARQUET, 1.0, 0.0)])?;
    // Benches: the wooden chairs row over the seating (bench and knee room, 0.8 m deep), the hard
    // row over the rest of their faces.
    let bench = |x: (f64, f64), y: (f64, f64)| block(x, y, (0.42, 0.47), &boards);
    let benches = pew_surface(
        "benches",
        m::WOODEN_CHAIRS,
        seating_share(&bench((7.0, 34.0), (0.3, 0.7)), 27.0 * 0.8),
    )?;
    let mut solids = Vec::new();
    // Long tables down both walls with a bench against the wall, and two more down the middle with
    // a bench either side, leaving the centre aisle clear.
    for (table, seats) in [
        ((0.9, 1.7), vec![(0.3, 0.7)]),
        ((10.3, 11.1), vec![(11.3, 11.7)]),
        ((3.5, 4.3), vec![(2.9, 3.3), (4.5, 4.9)]),
        ((7.7, 8.5), vec![(7.1, 7.5), (8.7, 9.1)]),
    ] {
        solids.push(block((7.0, 34.0), table, (0.72, 0.77), &boards));
        for y in seats {
            solids.push(block((7.0, 34.0), y, (0.42, 0.47), &benches));
        }
    }
    solids.extend([
        // A timber dais across the west end with the high table and its bench.
        platform((0.05, 5.5), (0.05, 11.95), (0.03, 0.33), m::WOOD_FLOOR)?,
        block((1.0, 1.9), (2.0, 10.0), (1.05, 1.1), &boards),
        block((0.3, 0.7), (2.0, 10.0), (0.75, 0.8), &benches),
        // The reader's pulpit corbelled out of its bay, with its parapet.
        block((16.55, 19.45), (-1.15, 0.6), (2.4, 2.7), &boards),
        block((16.55, 19.45), (0.4, 0.6), (2.75, 3.6), &boards),
    ]);
    Ok(space(
        room.with_solids(&solids)?,
        (
            sources(v(4.0, 6.0, 1.6), v(4.0, 4.5, 1.6), v(4.0, 7.5, 1.6)),
            positions(v(14.0, 5.6, 1.5), v(30.0, 6.6, 1.5)),
        ),
        7.0,
        "long tables and benches, unoccupied",
        reported(
            Decay::T30,
            mid((3.0, 5.0)),
            "estimate: no published measurement",
        ),
        vec![
            "a hall 36 m by 12 m whose walls rise 7 m to a round barrel vault of eight facets; the reader's pulpit corbelled out of a bay in the south wall",
            "four long tables (the parquet row) as slabs with benches as solids, the wooden chairs row over the benches' seating area and the hard row over the rest; a timber dais at the west end with the high table and its bench",
            "wainscot wood lining over a quarter of the walls, tapestries velour, windows over 15 %",
        ],
    ))
}
