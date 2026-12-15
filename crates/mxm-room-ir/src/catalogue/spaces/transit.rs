use std::collections::HashMap;

use super::*;

pub fn car_park() -> Result<Space, Error> {
    const SLAB: f64 = 2.6;
    let walls = surface(
        "walls",
        &[
            part(m::BLOCK_COARSE, 0.6, 0.1),
            relief(m::BLOCK_PAINTED, 0.4, 0.2),
        ],
    )?;
    let floor = surface("floor", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?;
    // The downstand beams are solids now; pipes, trays and lights stay by depth.
    let slab = surface("slab soffit and services", &[relief(m::HARD, 1.0, 0.2)])?;
    let concrete = surface("columns, beams and ramp", &[part(m::HARD, 1.0, 0.0)])?;
    let cars = surface(
        "parked cars",
        &[part(m::GLASS, 0.3, 0.2), part(m::HARD, 0.7, 0.3)],
    )?;
    // The plan: 60 by 36 m less a stair and lift core in one corner, and a covered ramp along the
    // y = 0 wall at the far end, rising to its portal onto the street.
    let (w, portal) = (0, 3);
    let room = regions(
        &[
            Plan {
                points: vec![
                    ((0.0, 0.0), w),
                    ((38.0, 0.0), w),
                    ((38.0, 6.5), w),
                    ((60.0, 6.5), w),
                    ((60.0, 36.0), w),
                    ((7.0, 36.0), w),
                    ((7.0, 29.0), w),
                    ((0.0, 29.0), w),
                ],
                floor: 1,
                ceiling: 2,
                height: SLAB,
            },
            Plan {
                points: vec![
                    ((38.0, 0.0), w),
                    ((60.0, 0.0), portal),
                    ((60.0, 6.5), w),
                    ((38.0, 6.5), w),
                ],
                floor: 1,
                ceiling: 2,
                height: 5.2,
            },
        ],
        vec![walls, floor, slab, Material::anechoic()],
    )?;
    // Rows of bays run along y, the cars' length along x, between aisles 6.5 m wide: a wall row,
    // three double rows, and a cross aisle at the far end; the ramp cuts the last rows short.
    // Flat-slab columns 0.5 m square stand at the front of each row every 7.5 m, under downstand
    // beams 0.4 m deep along the column lines; all clear the floor and slab by 3 cm.
    let column_lines = [4.75, 11.75, 21.25, 28.25, 37.75, 44.75, 54.25];
    let mut solids = Vec::new();
    for &x in &column_lines {
        // The core cuts the first line short, the ramp the last three.
        let y0 = if x > 37.0 { 6.6 } else { 0.1 };
        let y1 = if x < 7.5 { 28.9 } else { 35.9 };
        solids.push(block(
            (x - 0.25, x + 0.25),
            (y0, y1),
            (2.17, SLAB - 0.03),
            &concrete,
        ));
        for y in [7.5, 15.0, 22.5, 30.0] {
            if y > y0 && y < y1 {
                solids.push(block(
                    (x - 0.25, x + 0.25),
                    (y - 0.25, y + 0.25),
                    (0.03, 2.14),
                    &concrete,
                ));
            }
        }
    }
    // The ramp up to the street, 13 % over 21.6 m, as a wedge on its bay's floor.
    solids.push(Prism {
        section: vec![(38.3, 0.03), (59.9, 0.03), (59.9, 2.9)],
        y: (0.05, 6.45),
        material: concrete.clone(),
    });
    // Parked cars nose-in, each a side profile 4.4 m long and 1.45 m high swept over its 1.8 m
    // width, centred in bays 2.33 m wide between the columns: a weekday's third of the 89 bays.
    // Each row: its rear (aisle) end, which way its noses point, and the bays taken by index.
    let rows: [(f64, f64, &[usize]); 7] = [
        (4.7, -1.0, &[0, 1, 3, 4, 7, 9, 10]),
        (11.8, 1.0, &[1, 2, 5, 8, 11, 12]),
        (21.2, -1.0, &[0, 3, 4, 6, 10]),
        (28.3, 1.0, &[2, 5, 6, 9, 13]),
        (37.7, -1.0, &[1, 4, 7, 8, 12]),
        (44.8, 1.0, &[3, 4, 7, 10]),
        (54.2, -1.0, &[5, 6, 9]),
    ];
    let bay_centres: Vec<f64> = (0..5)
        .flat_map(|j| [1.42, 3.75, 6.08].map(|c| 7.5 * f64::from(j) + c))
        .filter(|&y| y < 35.0)
        .collect();
    for (rear, nose, bays) in rows {
        for &bay in bays {
            let y = bay_centres[bay];
            solids.push(car(rear, nose, (y - 0.9, y + 0.9), &cars));
        }
    }
    Ok(Space {
        room: room.with_solids(&solids)?,
        air: Air::standard(),
        sources: sources(v(8.0, 9.0, 1.6), v(8.0, 8.0, 1.6), v(8.0, 10.0, 1.6)),
        // Both listeners stand in aisles, in sight of the source over the cars and between the
        // columns: the release's spots fell inside the rows of cars.
        positions: positions(v(24.5, 11.0, 1.6), v(57.0, 20.0, 1.6)),
        non_diffuse: true,
        seam_hz: None,
        max_time_s: 5.0,
        occupancy: "35 parked cars, about a third of the bays",
        reference: reported(
            Decay::T30,
            mid((3.0, 3.0)),
            "estimate (research notes §18): a course handout's ≈ 3 s",
        ),
        notes: vec![
            "a flat slab 2.6 m up over 60 by 36 m, a stair and lift core in one corner, and a covered ramp along one wall under the deck above, 5.2 m high: its portal onto the street absorbs",
            "walls of coarse unpainted block over 60 % of their area, painted block over the rest",
            "27 columns 0.5 m square on a 7.5 m grid at the row fronts, under downstand beams 0.4 m deep, as solids; pipes, trays and lights on the soffit by depth",
            "35 parked cars as solids, each a side profile (bonnet, windscreen, roof, rear screen) over its width, glass over 30 % of their faces; the ramp a concrete wedge",
            "a flat, wide room: its field is two-dimensional, so the scene is non-diffuse",
        ],
    })
}

pub fn rail_tunnel() -> Result<Space, Error> {
    const LENGTH: f64 = 400.0;
    const HALF_WIDTH: f64 = 4.2;
    const SPRING: f64 = 2.8;
    const FACETS: usize = 10;
    // Slab track: no ballast under the rails; gravel in the drains either side of the slab, over a
    // quarter of the invert, as the release's gravel-filled troughs.
    let invert = surface(
        "invert and drains",
        &[
            part(m::CONCRETE_FLOOR, 0.75, 0.0),
            part(m::BALLAST, 0.25, 0.1),
        ],
    )?;
    let slab = surface(
        "track slab, rails and fastenings",
        &[relief(m::CONCRETE_FLOOR, 1.0, 0.2)],
    )?;
    // Timber boards over the cess walkway's cable trough, concrete lids on the other.
    let walkway = surface(
        "walkway boards and trough lids",
        &[part(m::WOOD_LINING, 0.1, 0.0), part(m::HARD, 0.9, 0.0)],
    )?;
    // Cable brackets, the overhead line and segment joints by depth.
    let lining = surface("concrete lining", &[relief(m::HARD, 1.0, 0.3)])?;
    let (ends, inv, trk, walk, lin) = (0, 1, 2, 3, 4);
    // Cross-section in (y, z), counter-clockwise: the invert, a track slab 3.2 m wide and 0.35 m
    // high, a cable trough on the right and a cess walkway on the left, both 0.6 m high, vertical
    // sides to 2.8 m and a semicircular arch of ten facets.
    let mut section = vec![
        ((-3.3, 0.0), inv),
        ((-1.6, 0.0), trk),
        ((-1.6, 0.35), trk),
        ((1.6, 0.35), trk),
        ((1.6, 0.0), inv),
        ((3.4, 0.0), walk),
        ((3.4, 0.6), walk),
        ((HALF_WIDTH, 0.6), lin),
    ];
    for i in 0..FACETS {
        let theta = PI * i as f64 / FACETS as f64;
        section.push((
            (HALF_WIDTH * theta.cos(), SPRING + HALF_WIDTH * theta.sin()),
            lin,
        ));
    }
    section.extend([
        ((-HALF_WIDTH, SPRING), lin),
        ((-HALF_WIDTH, 0.6), walk),
        ((-3.3, 0.6), walk),
    ]);
    let (right_wall, left_wall) = (7, 8 + FACETS);
    // Refuge niches 2 m wide, 2 m high and 1 m deep every 25 m, on alternate sides, at walkway
    // level.
    let niches: Vec<Recess> = (0..16)
        .map(|k| {
            let x = 12.5 + 25.0 * k as f64;
            Recess {
                edge: if k % 2 == 0 { left_wall } else { right_wall },
                at_start: k % 2 == 1,
                x: (x - 1.0, x + 1.0),
                reach: 2.0,
                depth: 1.0,
                back: lin,
                sides: lin,
            }
        })
        .collect();
    let room = tunnel(
        &section,
        LENGTH,
        ends,
        &niches,
        &[],
        vec![Material::anechoic(), invert, slab, walkway, lining],
    )?;
    Ok(Space {
        room,
        air: Air::standard(),
        sources: sources(v(200.0, 0.0, 1.6), v(200.0, -1.5, 1.6), v(200.0, 1.5, 1.6)),
        positions: positions(v(215.0, 0.8, 1.6), v(300.0, -1.0, 1.6)),
        non_diffuse: true,
        seam_hz: None,
        max_time_s: 12.0,
        occupancy: "no train",
        reference: reported(
            Decay::T30,
            octaves([
                (8.9, 10.2),
                (6.5, 7.6),
                (5.6, 5.9),
                (5.5, 5.7),
                (4.1, 4.3),
                (2.6, 2.7),
            ]),
            "Ridley & Spearritt Table 8: one rectangular road tunnel, a proxy",
        ),
        notes: vec![
            "400 m of a longer single-track tunnel: both cut ends absorb, standing for the tunnel beyond",
            "a horseshoe section: an arch of ten facets on vertical sides, a concrete track slab 0.35 m high with rails and fastenings by depth, a cess walkway and a cable trough 0.6 m high along the sides, gravel in the drains between them",
            "timber boards over the walkway's cable trough are the wood lining row, a tenth of the walkway and trough faces",
            "16 refuge niches 2 by 2 by 1 m, every 25 m on alternate sides at walkway level; cable brackets, the overhead line and segment joints on the lining by depth (0.3 m)",
            "the render ends at 10 s with a 0.5 s fade; metrics come from the uncapped render",
        ],
    })
}

pub fn station_concourse() -> Result<Space, Error> {
    const LENGTH: f64 = 80.0;
    const EAVES: f64 = 8.5;
    let walls = surface(
        "walls",
        &[
            part(m::BLOCK_PAINTED, 0.5, 0.5),
            part(m::GLASS, 0.25, 0.0),
            part(m::HARD, 0.10, 1.0),
            part(m::GLASS_WOOL, 0.15, 0.0),
        ],
    )?;
    let floor = surface("floor", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?;
    let roof = surface(
        "roof",
        &[
            part(m::HARD, 0.2, 1.5),
            part(m::GLASS, 0.25, 0.0),
            part(m::GLASS_WOOL, 0.55, 0.0),
        ],
    )?;
    let screens = surface(
        "glazed end screens",
        &[part(m::GLASS, 0.7, 0.0), part(m::HARD, 0.3, 0.5)],
    )?;
    let shop = surface(
        "shop and ticket-office interiors",
        &[
            part(m::PLATE_GLASS, 0.3, 0.0),
            part(m::WOOD_LINING, 0.4, 0.3),
            part(m::HARD, 0.3, 0.3),
        ],
    )?;
    let reveal = surface("unit reveals", &[part(m::HARD, 1.0, 0.0)])?;
    let (ends, fl, wall, rf, units, rev) = (0, 1, 2, 3, 4, 5);
    // Cross-section in (y, z): the floor 40 m wide, side walls 8.5 m high, a shallow arched roof of
    // six facets rising to 14.5 m on two rows of columns; glazed screens close both ends.
    let arc = |y: f64| -21.83 + (36.33_f64.powi(2) - (y - 20.0).powi(2)).sqrt();
    let mut section = vec![((0.0, 0.0), fl), ((40.0, 0.0), wall)];
    for k in 0..6 {
        let y = 40.0 - 20.0 * k as f64 / 3.0;
        section.push(((y, if k == 0 { EAVES } else { arc(y) }), rf));
    }
    section.push(((0.0, EAVES), wall));
    // Three shop units 10 m wide and 5 m deep off the y = 40 wall, open-fronted, 4.5 m high, and
    // the ticket office 12 m wide and 4 m deep off the other.
    let mut recesses: Vec<Recess> = [8.0, 30.0, 62.0]
        .iter()
        .map(|&x| Recess {
            edge: 1,
            at_start: true,
            x: (x, x + 10.0),
            reach: 4.5,
            depth: 5.0,
            back: units,
            sides: rev,
        })
        .collect();
    recesses.push(Recess {
        edge: 8,
        at_start: false,
        x: (34.0, 46.0),
        reach: 3.5,
        depth: 4.0,
        back: units,
        sides: rev,
    });
    let room = tunnel(
        &section,
        LENGTH,
        ends,
        &recesses,
        &[],
        vec![screens, floor, walls, roof, shop, reveal],
    )?;
    let steel = surface("columns and roof ties", &[part(m::HARD, 1.0, 0.0)])?;
    let kiosk = surface(
        "kiosks",
        &[
            part(m::PLATE_GLASS, 0.5, 0.0),
            part(m::WOOD_LINING, 0.5, 0.2),
        ],
    )?;
    let bench = surface(
        "benches",
        &[part(m::WOODEN_CHAIRS, 0.25, 0.0), part(m::HARD, 0.75, 0.0)],
    )?;
    let gate = surface("ticket gates", &[part(m::HARD, 1.0, 0.0)])?;
    let board = surface(
        "departure boards",
        &[part(m::GLASS, 0.5, 0.0), part(m::HARD, 0.5, 0.0)],
    )?;
    let mut solids = Vec::new();
    // Steel columns 0.6 m square every 10 m under the roof's two inner ridges, carrying tie beams
    // across the hall; the trusses above them stay in the roof's depth.
    for k in 1..8 {
        let x = 10.0 * k as f64;
        for y in [40.0 / 3.0, 80.0 / 3.0] {
            solids.push(block(
                (x - 0.3, x + 0.3),
                (y - 0.3, y + 0.3),
                (0.03, 7.87),
                &steel,
            ));
        }
        solids.push(block((x - 0.25, x + 0.25), (0.3, 39.7), (7.9, 8.4), &steel));
    }
    // The ticket gate line across the hall at x = 55: three banks of four cabinets 1.6 m long with
    // 0.6 m lanes, clear of the column rows; three kiosks, two of them beyond it, four benches,
    // and two departure boards hung over the hall.
    for y0 in [4.0, 16.0, 28.0] {
        for i in 0..4 {
            let y = y0 + 0.9 * i as f64;
            solids.push(block((54.2, 55.8), (y, y + 0.3), (0.03, 1.05), &gate));
        }
    }
    for x in [60.0, 68.0] {
        solids.push(block((x, x + 5.0), (30.0, 34.0), (0.03, 3.2), &kiosk));
    }
    solids.push(block((22.0, 27.0), (30.0, 34.0), (0.03, 3.2), &kiosk));
    for x in [22.0, 32.0, 42.0, 66.0] {
        solids.push(block((x, x + 2.4), (8.0, 9.0), (0.2, 0.6), &bench));
    }
    for x in [35.0, 75.0] {
        solids.push(block((x, x + 0.3), (14.5, 25.5), (4.5, 6.5), &board));
    }
    Ok(space(
        room.with_solids(&solids)?,
        (
            sources(v(10.0, 20.0, 2.0), v(10.0, 17.0, 2.0), v(10.0, 23.0, 2.0)),
            positions(v(25.0, 18.5, 1.6), v(65.0, 24.0, 1.6)),
        ),
        6.0,
        "empty",
        reported(
            Decay::T30,
            mid((1.9, 3.0)),
            "AAS2015 paper 94 Table 5: one concourse, five positions, mid band",
        ),
        vec![
            "a concourse 80 by 40 m: side walls 8.5 m high under a shallow arched roof of six facets rising to 14.5 m, glazed screens at both ends; skylights over a quarter of the roof, absorbent lining over 55 %, trusses by depth (1.5 m)",
            "fourteen steel columns in two rows carrying seven tie beams across the hall, as solids",
            "three open-fronted shop units and a ticket office as recesses off the side walls, their interiors (counters, shelving, glazing) a blend",
            "a ticket gate line of twelve cabinets, three kiosks, four benches and two hanging departure boards, as solids",
        ],
    ))
}

pub fn pedestrian_underpass() -> Result<Space, Error> {
    const SOFFIT: f64 = 3.0;
    const STREET: f64 = 3.6;
    let floor = surface("floor", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?;
    let walls = surface(
        "walls",
        &[part(m::TILE, 0.7, 0.0), part(m::BLOCK_PAINTED, 0.3, 0.0)],
    )?;
    // Concrete with a strip of perforated metal panels along the light line; the open wells now
    // carry much of the absorption the release's wider panel ceiling did.
    let ceiling = surface(
        "soffit",
        &[
            relief(m::HARD, 0.88, 0.15),
            part(m::PERFORATED_METAL, 0.12, 0.1),
        ],
    )?;
    let well = surface(
        "stair well walls",
        &[part(m::TILE, 0.5, 0.0), part(m::HARD, 0.5, 0.0)],
    )?;
    let door = surface("plant-room door", &[part(m::HARD, 1.0, 0.0)])?;
    let stair = surface("stairs", &[relief(m::HARD, 1.0, 0.15)])?;
    let (wall, fl, soffit, open, wl, dr) = (0, 1, 2, 3, 4, 5);
    // The plan: the release's 36 m of covered box 6 m wide under the road, from x = 6 to 42, an
    // open stair well 6 m long at each end, its top and its end onto the pavement open, and a
    // plant-room door in a reveal halfway.
    let room = regions(
        &[
            Plan {
                points: vec![
                    ((0.0, 0.0), wl),
                    ((6.0, 0.0), wl),
                    ((6.0, 6.0), wl),
                    ((0.0, 6.0), open),
                ],
                floor: fl,
                ceiling: open,
                height: STREET,
            },
            Plan {
                points: vec![
                    ((6.0, 0.0), wall),
                    ((42.0, 0.0), wall),
                    ((42.0, 6.0), wall),
                    ((24.6, 6.0), wall),
                    ((23.4, 6.0), wall),
                    ((6.0, 6.0), wall),
                ],
                floor: fl,
                ceiling: soffit,
                height: SOFFIT,
            },
            Plan {
                points: vec![
                    ((23.4, 6.0), wall),
                    ((24.6, 6.0), wall),
                    ((24.6, 6.3), dr),
                    ((23.4, 6.3), wall),
                ],
                floor: fl,
                ceiling: soffit,
                height: 2.2,
            },
            Plan {
                points: vec![
                    ((42.0, 0.0), wl),
                    ((48.0, 0.0), open),
                    ((48.0, 6.0), wl),
                    ((42.0, 6.0), wl),
                ],
                floor: fl,
                ceiling: open,
                height: STREET,
            },
        ],
        vec![walls, floor, ceiling, Material::anechoic(), well, door],
    )?;
    // Each stair rises 3.5 m over the well's 6 m to the pavement, its steps by depth.
    let solids = [
        Prism {
            section: vec![(0.05, 0.03), (5.95, 0.03), (0.05, 3.5)],
            y: (0.05, 5.95),
            material: stair.clone(),
        },
        Prism {
            section: vec![(42.05, 0.03), (47.95, 0.03), (47.95, 3.5)],
            y: (0.05, 5.95),
            material: stair,
        },
    ];
    Ok(Space {
        non_diffuse: true,
        ..space(
            room.with_solids(&solids)?,
            (
                sources(v(8.0, 3.0, 1.6), v(8.0, 2.0, 1.6), v(8.0, 4.0, 1.6)),
                positions(v(14.0, 2.7, 1.6), v(27.0, 3.6, 1.6)),
            ),
            3.5,
            "empty",
            reported(
                Decay::T30,
                mid((1.0, 2.0)),
                "estimate: no published measurement",
            ),
            vec![
                "36 m of tiled box 6 m wide under the road, its soffit concrete with a strip of perforated metal panels (12 %) and recessed lights by depth, a plant-room door in a reveal",
                "at each end an open stair well 6 m long rising 3.5 m to the pavement, the stair a solid with its steps by depth; the wells' tops and their ends onto the pavement absorb, standing for the street; below the seam their fitted boundary reflects about 5 %",
                "a long, narrow space keeps its flutter discrete, so the scene is non-diffuse",
            ],
        )
    })
}

pub fn metro_platform() -> Result<Space, Error> {
    const LENGTH: f64 = 120.0;
    const PLATFORM: f64 = 1.1;
    const CEILING: f64 = 6.5;
    let track_bed = surface(
        "track bed",
        &[
            part(m::BALLAST, 0.5, 0.3),
            part(m::CONCRETE_FLOOR, 0.5, 0.0),
        ],
    )?;
    let edge = surface("platform edge and refuge", &[part(m::HARD, 1.0, 0.0)])?;
    // Benches, machines and signs are solids now, out of the platform's blend.
    let platform = surface("platform", &[part(m::TILE, 1.0, 0.0)])?;
    let wall = surface(
        "platform wall",
        &[
            part(m::TILE, 0.55, 0.0),
            part(m::BLOCK_PAINTED, 0.35, 0.0),
            part(m::GLASS, 0.1, 0.0),
        ],
    )?;
    // An expanded-metal mesh ceiling over mineral wool (the mineral board row) between bands of
    // concrete soffit, services by depth.
    let ceiling = surface(
        "ceiling",
        &[
            relief(m::HARD, 0.71, 0.5),
            relief(m::MINERAL_BOARD, 0.29, 0.5),
        ],
    )?;
    // Enamel cladding panels on a frame over mineral wool, a panel absorber: the bass trap row
    // (plywood over a cavity and mineral board) is the nearest.
    let track_wall = surface(
        "track wall",
        &[
            part(m::BLOCK_PAINTED, 0.9, 0.0),
            part(m::BASS_TRAP, 0.1, 0.0),
        ],
    )?;
    let well = surface("stair wells", &[part(m::BLOCK_PAINTED, 1.0, 0.0)])?;
    let (ends, bed, edg, plat, wl, ceil, tw, well_walls, concourse) = (0, 1, 2, 3, 4, 5, 6, 7, 8);
    // Cross-section in (y, z): the track bed, the refuge under the platform's edge (0.6 m deep,
    // 0.75 m high), the coping, the platform 1.1 m up, its wall, the ceiling, the track wall.
    let section = [
        ((0.0, 0.0), bed),
        ((5.6, 0.0), edg),
        ((5.6, 0.75), edg),
        ((5.0, 0.75), edg),
        ((5.0, PLATFORM), plat),
        ((16.0, PLATFORM), wl),
        ((16.0, CEILING), ceil),
        ((0.0, CEILING), tw),
    ];
    // Two exits: a stair and escalator bank 4.4 m wide by the platform wall, each rising 6.2 m at
    // 30° to the concourse through a well in the ceiling slab, 7.5 m long and 4.6 m wide; the
    // well's top opens into the concourse and absorbs.
    let feet = [44.0, 100.0];
    let rise = 7.3 - (PLATFORM + 0.03);
    let run = rise / 30.0_f64.to_radians().tan();
    let wells: Vec<Recess> = feet
        .iter()
        .map(|&x| Recess {
            edge: 6,
            at_start: true,
            x: (x + 5.0, x + run + 1.8),
            reach: 4.6,
            depth: 2.5,
            back: concourse,
            sides: well_walls,
        })
        .collect();
    let room = tunnel(
        &section,
        LENGTH,
        ends,
        &wells,
        &[],
        vec![
            Material::anechoic(),
            track_bed,
            edge,
            platform,
            wall,
            ceiling,
            track_wall,
            well,
            Material::anechoic(),
        ],
    )?;
    let concrete = surface("columns and beam", &[part(m::HARD, 1.0, 0.0)])?;
    let stair = surface(
        "stairs and escalators",
        &[relief(m::HARD, 0.8, 0.2), part(m::GLASS, 0.2, 0.0)],
    )?;
    let bench = surface("benches", &[part(m::HARD, 1.0, 0.0)])?;
    let machine = surface(
        "ticket machines and help points",
        &[part(m::HARD, 0.7, 0.0), part(m::GLASS, 0.3, 0.0)],
    )?;
    let sign = surface("hanging signs", &[part(m::HARD, 1.0, 0.0)])?;
    let top = PLATFORM + 0.03;
    let mut solids = Vec::new();
    // A row of columns 0.6 m square every 8 m carries the roof slab through a longitudinal beam.
    for k in 1..15 {
        let x = 8.0 * k as f64;
        solids.push(block(
            (x - 0.3, x + 0.3),
            (8.2, 8.8),
            (top, 5.77),
            &concrete,
        ));
    }
    solids.push(block(
        (0.1, LENGTH - 0.1),
        (8.1, 8.9),
        (5.8, CEILING - 0.03),
        &concrete,
    ));
    for &x in &feet {
        solids.push(Prism {
            section: vec![(x, top), (x + run, top), (x + run, 7.3)],
            y: (11.5, 15.9),
            material: stair.clone(),
        });
    }
    // Benches against the platform wall between the exits, machines and help points, signs hung
    // over the platform's edge zone.
    for x in [12.0, 26.0, 36.0, 72.0, 80.0, 90.0] {
        solids.push(block((x, x + 1.8), (15.3, 15.8), (top, top + 0.45), &bench));
    }
    for x in [30.0, 64.0, 94.0] {
        solids.push(block(
            (x, x + 1.2),
            (15.0, 15.9),
            (top, top + 1.8),
            &machine,
        ));
    }
    for x in [20.0, 58.0, 96.0] {
        solids.push(block((x, x + 2.4), (6.6, 6.75), (4.2, 4.8), &sign));
    }
    Ok(Space {
        non_diffuse: true,
        ..space(
            room.with_solids(&solids)?,
            (
                sources(v(20.0, 10.5, 2.7), v(20.0, 8.0, 2.7), v(20.0, 13.0, 2.7)),
                positions(v(34.0, 10.0, 2.7), v(90.0, 11.3, 2.7)),
            ),
            5.0,
            "no train",
            reported(
                Decay::T30,
                octaves([
                    (1.73, 1.73),
                    (2.44, 2.44),
                    (2.05, 2.05),
                    (1.71, 1.71),
                    (1.47, 1.47),
                    (1.11, 1.11),
                ]),
                "Hládek et al. Table I: one underground platform",
            ),
            vec![
                "a 120 m side platform beside one track in a cut-and-cover box; the ends open into running tunnels and absorb",
                "a refuge under the platform's edge; a row of columns every 8 m under a longitudinal beam; two stair and escalator banks rising to the concourse through wells in the ceiling slab, whose tops absorb; benches, ticket machines and hanging signs, as solids",
                "an expanded-metal mesh ceiling over mineral wool (the mineral board row) over 29 % of the soffit, services by depth (0.5 m); enamel cladding panels on a frame over mineral wool over a tenth of the track wall, the bass trap row the nearest (a panel absorber)",
                "a long, low space keeps its specular structure discrete, so the scene is non-diffuse",
            ],
        )
    })
}

pub fn road_tunnel() -> Result<Space, Error> {
    const LENGTH: f64 = 400.0;
    const WIDTH: f64 = 10.5;
    const HEIGHT: f64 = 6.2;
    const KERB: f64 = 0.25;
    let road = surface(
        "road",
        &[part(m::CONCRETE_FLOOR, 0.9, 0.0), relief(m::HARD, 0.1, 0.2)],
    )?;
    let walkway = surface("walkways and kerbs", &[part(m::HARD, 1.0, 0.0)])?;
    // Lights, cable trays and signs by depth; absorbent panels spread along the walls, and the
    // lay-by's own back wall.
    let walls = surface(
        "walls",
        &[
            relief(m::HARD, 0.8, 0.2),
            part(m::BLOCK_PAINTED, 0.15, 0.0),
            part(m::PERFORATED_METAL, 0.05, 0.0),
        ],
    )?;
    let ceiling = surface("soffit", &[relief(m::HARD, 1.0, 0.2)])?;
    let panels = surface(
        "lay-by wall",
        &[
            part(m::PERFORATED_METAL, 0.9, 0.05),
            part(m::HARD, 0.1, 0.0),
        ],
    )?;
    let recess = surface("niches and passages", &[part(m::HARD, 1.0, 0.0)])?;
    let doors = surface("cross-passage doors", &[part(m::HARD, 1.0, 0.0)])?;
    let steel = surface("jet fans and signs", &[part(m::HARD, 1.0, 0.0)])?;
    let (ends, rd, walk, wall, soffit, layby, rec, door, fan) = (0, 1, 2, 3, 4, 5, 6, 7, 8);
    // Cross-section in (y, z), counter-clockwise: two lanes and their hard strips between raised
    // walkways 1 m wide, vertical walls, a flat soffit.
    let section = [
        ((1.0, 0.0), rd),
        ((WIDTH - 1.0, 0.0), walk),
        ((WIDTH - 1.0, KERB), walk),
        ((WIDTH, KERB), wall),
        ((WIDTH, HEIGHT), soffit),
        ((0.0, HEIGHT), wall),
        ((0.0, KERB), walk),
        ((1.0, KERB), walk),
    ];
    let (right, left) = (3, 5);
    let mut recesses = vec![
        // An emergency lay-by 40 m long and 3 m deep, its back wall lined with absorbent panels.
        Recess {
            edge: right,
            at_start: true,
            x: (100.0, 140.0),
            reach: 4.75,
            depth: 3.0,
            back: layby,
            sides: rec,
        },
    ];
    // Emergency niches 1.6 m wide, 2.3 m high and 1 m deep every 100 m on the left.
    for x in [60.0, 160.0, 260.0, 360.0] {
        recesses.push(Recess {
            edge: left,
            at_start: false,
            x: (x - 0.8, x + 0.8),
            reach: 2.3,
            depth: 1.0,
            back: rec,
            sides: rec,
        });
    }
    // Cross passages to the other bore on the right, their doors 1.5 m in.
    for x in [70.0, 300.0] {
        recesses.push(Recess {
            edge: right,
            at_start: true,
            x: (x - 1.25, x + 1.25),
            reach: 2.6,
            depth: 1.5,
            back: door,
            sides: rec,
        });
    }
    // Jet fans in pairs every 100 m, each 1.25 m across and 5.5 m long with its silencers, hung
    // 0.15 m under the soffit.
    let r = 0.625 / (PI / 8.0).cos();
    let mut solids: Vec<AlongX> = Vec::new();
    for x in [45.0, 145.0, 245.0, 345.0] {
        for y in [3.4, 7.1] {
            let section = (0..8)
                .map(|k| {
                    let a = PI * (2 * k + 1) as f64 / 8.0;
                    (y + r * a.cos(), HEIGHT - 0.15 - 0.625 + r * a.sin())
                })
                .collect();
            solids.push((section, (x - 2.75, x + 2.75), fan));
        }
    }
    let room = tunnel(
        &section,
        LENGTH,
        ends,
        &recesses,
        &solids,
        vec![
            Material::anechoic(),
            road,
            walkway,
            walls,
            ceiling,
            panels,
            recess,
            doors,
            steel.clone(),
        ],
    )?;
    // Variable message signs hung across the lanes.
    let signs: Vec<Prism> = [120.0, 320.0]
        .iter()
        .map(|&x| block((x, x + 0.4), (1.75, 8.75), (4.4, 5.6), &steel))
        .collect();
    Ok(Space {
        non_diffuse: true,
        ..space(
            room.with_solids(&signs)?,
            (
                sources(
                    v(200.0, 5.25, 1.6),
                    v(200.0, 3.75, 1.6),
                    v(200.0, 6.75, 1.6),
                ),
                positions(v(215.0, 4.9, 1.6), v(300.0, 6.0, 1.6)),
            ),
            12.0,
            "no traffic",
            reported(
                Decay::T30,
                octaves([
                    (8.9, 10.2),
                    (6.5, 7.6),
                    (5.6, 5.9),
                    (5.5, 5.7),
                    (4.1, 4.3),
                    (2.6, 2.7),
                ]),
                "Ridley & Spearritt Table 8: one rectangular road tunnel, four positions",
            ),
            vec![
                "400 m of a longer rectangular tunnel: both cut ends absorb, standing for the tunnel beyond",
                "two lanes between raised walkways 1 m wide; no row for asphalt: the concrete floor row stands for it",
                "absorbent wall panels (the perforated metal row) over 5 % of the walls; an emergency lay-by 40 m long and 3 m deep, its back wall lined with them too; four emergency niches and two cross passages to the other bore",
                "eight jet fans in pairs and two variable message signs as solids; lights and cable trays by depth",
                "the render ends at 10 s with a 0.5 s fade; metrics come from the uncapped render",
            ],
        )
    })
}

pub fn airport_terminal() -> Result<Space, Error> {
    const LENGTH: f64 = 120.0;
    const EAVES: f64 = 13.0;
    const MEZZANINE: f64 = 6.0;
    // The curtain walls' double-glazed units resonate below 500 Hz: the ordinary window glass row
    // is nearer for them than heavy plate glass.
    let walls = surface(
        "curtain walls and cores",
        &[
            part(m::GLASS, 0.55, 1.0),
            part(m::HARD, 0.30, 1.0),
            part(m::GLASS_WOOL, 0.15, 0.1),
        ],
    )?;
    let floor = surface(
        "floor",
        &[part(m::TILE, 0.75, 0.0), part(m::CARPET, 0.25, 0.01)],
    )?;
    let roof = surface(
        "roof",
        &[
            part(m::PERFORATED_METAL, 0.6, 1.5),
            part(m::PLATE_GLASS, 0.2, 0.0),
            part(m::HARD, 0.2, 1.5),
        ],
    )?;
    let lobby = surface("entrance lobbies", &[part(m::PLATE_GLASS, 1.0, 0.0)])?;
    let (ends, fl, wall, rf, lob) = (0, 1, 2, 3, 4);
    // Cross-section in (y, z): the landside curtain wall at y = 0 and the airside one at y = 60,
    // 13 m high, under a shallow vaulted roof of six facets rising to 21 m; cores close both ends.
    let arc = |y: f64| -39.25 + (60.25_f64.powi(2) - (y - 30.0).powi(2)).sqrt();
    let mut section = vec![((0.0, 0.0), fl), ((60.0, 0.0), wall)];
    for y in [60.0, 50.0, 40.0, 30.0, 20.0, 10.0] {
        section.push(((y, if y == 60.0 { EAVES } else { arc(y) }), rf));
    }
    section.push(((0.0, EAVES), wall));
    // Two glazed entrance lobbies 6 m wide, 3.5 m high and 4 m deep off the landside wall.
    let lobbies: Vec<Recess> = [35.0, 79.0]
        .iter()
        .map(|&x| Recess {
            edge: 8,
            at_start: false,
            x: (x, x + 6.0),
            reach: 3.5,
            depth: 4.0,
            back: lob,
            sides: lob,
        })
        .collect();
    // Escalator banks 3 m wide rising 6.4 m at 30° to the mezzanine along the airside.
    let run = 6.35 / 30.0_f64.to_radians().tan();
    let escalators: Vec<AlongX> = [18.0, 99.0]
        .iter()
        .map(|&x| {
            (
                vec![(47.9 - run, 0.03), (47.9, 0.03), (47.9, 6.35)],
                (x, x + 3.0),
                5,
            )
        })
        .collect();
    let stairs = surface(
        "escalators",
        &[relief(m::HARD, 0.8, 0.2), part(m::PLATE_GLASS, 0.2, 0.0)],
    )?;
    let room = tunnel(
        &section,
        LENGTH,
        ends,
        &lobbies,
        &escalators,
        vec![walls.clone(), floor, walls, roof, lobby, stairs],
    )?;
    let steel = surface("columns", &[part(m::HARD, 1.0, 0.0)])?;
    let island = surface(
        "check-in islands",
        &[
            part(m::WOOD_LINING, 0.3, 0.2),
            part(m::HARD, 0.5, 0.0),
            part(m::PLATE_GLASS, 0.2, 0.0),
        ],
    )?;
    // The mezzanine slab's top and soffit are each 48 % of its faces: stone on top, a perforated
    // metal ceiling under it, concrete edges.
    let deck = surface(
        "mezzanine slab",
        &[
            part(m::TILE, 0.48, 0.0),
            part(m::PERFORATED_METAL, 0.48, 0.0),
            part(m::HARD, 0.04, 0.0),
        ],
    )?;
    let glass = surface("balustrade", &[part(m::PLATE_GLASS, 1.0, 0.0)])?;
    let shop = surface(
        "shop fronts",
        &[
            part(m::PLATE_GLASS, 0.5, 0.0),
            part(m::WOOD_LINING, 0.5, 0.2),
        ],
    )?;
    let screen = surface(
        "departure boards",
        &[part(m::GLASS, 0.5, 0.0), part(m::HARD, 0.5, 0.0)],
    )?;
    let mut solids = Vec::new();
    // Roof columns 1 m square on a 24 by 20 m grid.
    for k in 0..5 {
        let x = 12.0 + 24.0 * k as f64;
        for y in [20.0, 40.0] {
            solids.push(block(
                (x - 0.5, x + 0.5),
                (y - 0.5, y + 0.5),
                (0.03, 19.9),
                &steel,
            ));
        }
    }
    // Four check-in islands 24 m long: a bag belt and back panel 2.6 m high, desks either side.
    for x in [30.0, 54.0, 78.0, 102.0] {
        let y = (10.0, 34.0);
        solids.push(block((x - 1.0, x + 1.0), y, (0.03, 2.6), &island));
        solids.push(block((x - 1.85, x - 1.05), y, (0.03, 1.1), &island));
        solids.push(block((x + 1.05, x + 1.85), y, (0.03, 1.1), &island));
    }
    // A mezzanine along the airside wall on slender columns, a glass balustrade on its edge, shops
    // under it, and departure boards hung over the islands' ends.
    solids.push(block(
        (15.0, 105.0),
        (48.0, 59.9),
        (MEZZANINE, MEZZANINE + 0.4),
        &deck,
    ));
    solids.push(block(
        (15.0, 105.0),
        (48.05, 48.15),
        (MEZZANINE + 0.43, MEZZANINE + 1.5),
        &glass,
    ));
    for x in [30.0, 45.0, 60.0, 75.0, 90.0] {
        solids.push(block(
            (x - 0.25, x + 0.25),
            (48.35, 48.85),
            (0.03, 5.97),
            &steel,
        ));
    }
    for x in [16.0, 31.0, 46.0, 61.0, 76.0] {
        solids.push(block((x, x + 12.0), (52.0, 59.85), (0.03, 5.95), &shop));
    }
    for x in [30.0, 54.0, 78.0] {
        solids.push(block((x - 2.0, x + 2.0), (8.0, 8.3), (3.5, 5.5), &screen));
    }
    // Gate seating in two groups of four rows facing −x, 7 m long at a 1.6 m pitch. The medium
    // seats row is per area of seating, rows and the spaces between them, so the seats carry it
    // over that area and the hard row elsewhere.
    let (rows, pitch, length) = (4, 1.6, 7.0);
    let section = |x0: f64| ((x0, x0 + 0.5, x0 + 0.6), (0.2, 0.45, 0.85));
    let seat_faces = {
        let ((a, b, c), (z0, z1, z2)) = section(0.0);
        let perimeter = (c - a) + (z2 - z0) + (c - b) + (z2 - z1) + (b - a) + (z1 - z0);
        let area = (c - a) * (z1 - z0) + (c - b) * (z2 - z1);
        perimeter * length + 2.0 * area
    };
    let share = rows as f64 * pitch * length / (rows as f64 * seat_faces);
    let seating = surface(
        "gate seating",
        &[
            part(m::MEDIUM_SEATS, share, 0.6),
            part(m::HARD, 1.0 - share, 0.0),
        ],
    )?;
    for x0 in [40.0, 64.0] {
        for i in 0..rows {
            let (x, z) = section(x0 + pitch * i as f64);
            solids.push(seat_facing_minus_x(x, z, (38.5, 38.5 + length), &seating));
        }
    }
    Ok(space(
        room.with_solids(&solids)?,
        (
            // Source and listeners on the landside concourse in front of the check-in islands,
            // which would otherwise stand between them.
            sources(v(21.6, 6.0, 1.5), v(21.6, 3.0, 1.5), v(21.6, 9.0, 1.5)),
            positions(v(45.0, 5.5, 1.4), v(93.6, 7.0, 1.6)),
        ),
        9.0,
        "empty hall, rows of seats",
        reported(
            Decay::T30,
            mid((2.0, 3.5)),
            "estimate: below the enclosed shopping halls' 2.7–5.1 s (Kanev 2021), with an absorbing ceiling",
        ),
        vec![
            "a departures hall 120 by 60 m between curtain walls 13 m high, under a shallow vault of six facets rising to 21 m on ten columns; two glazed entrance lobbies off the landside",
            "four check-in islands (bag belt, back panel and desks), a mezzanine of shops and cafés along the airside on slender columns with a glass balustrade and a perforated metal ceiling under it, shops under it, two escalator banks up to it, departure boards and two groups of gate seating, as solids; the medium seats row over the seating's area, the hard row elsewhere",
            "stone floor as the glazed tile row, carpeted gate lounges; double-glazed curtain walls as the ordinary window glass row, mullions and fins 1.0 m deep; a perforated metal ceiling over 60 % of the roof, skylights over a fifth",
            "source and listeners on the landside concourse in front of the check-in islands, so each listener sees the source",
        ],
    ))
}

pub fn glass_atrium() -> Result<Space, Error> {
    let size = v(32.0, 30.0, 26.0);
    // The galleries are solids now; the walls are what stands behind them on every floor: office
    // and shop glazing, plaster, doors.
    let walls = surface(
        "walls",
        &[
            part(m::PLATE_GLASS, 0.50, 0.0),
            relief(m::PLASTER, 0.35, 0.3),
            relief(m::HARD, 0.15, 0.3),
        ],
    )?;
    // The planting beds are solids now, but for a strip along the façade; the café's padded chairs
    // stay a per-area row over a tenth of the floor.
    let floor = surface(
        "floor",
        &[
            part(m::TILE, 0.85, 0.0),
            part(m::MEDIUM_SEATS, 0.10, 0.6),
            part(m::BALLAST, 0.05, 0.3),
        ],
    )?;
    let ceiling = surface(
        "glass roof",
        &[
            relief(m::PLATE_GLASS, 0.6, 0.5),
            relief(m::HARD, 0.2, 0.5),
            relief(m::PERFORATED_METAL, 0.2, 0.5),
        ],
    )?;
    // A gallery slab's top is about 44 % of its faces: carpet there, plaster soffit and edges.
    let gallery = surface(
        "gallery floors",
        &[part(m::CARPET, 0.44, 0.01), part(m::PLASTER, 0.56, 0.0)],
    )?;
    let glass = surface("balustrades and lift", &[part(m::PLATE_GLASS, 1.0, 0.0)])?;
    let stair = surface("stair", &[relief(m::HARD, 1.0, 0.15)])?;
    let table = surface("café tables", &[part(m::HARD, 1.0, 0.0)])?;
    // A raised bed's top is about 43 % of its faces: gravel and soil there (the ballast row).
    let planter = surface(
        "planting beds",
        &[part(m::BALLAST, 0.43, 0.3), part(m::HARD, 0.57, 0.0)],
    )?;
    let mut solids = Vec::new();
    // Five floors of galleries 3 m deep along both long sides and the far end, open to the atrium
    // behind glass balustrades 1.1 m high.
    for k in 1..6 {
        let top = 4.5 * k as f64;
        let (slab, rail) = ((top - 0.35, top), (top + 0.03, top + 1.1));
        solids.push(block((0.05, 31.95), (0.05, 3.0), slab, &gallery));
        solids.push(block((0.05, 31.95), (2.85, 2.95), rail, &glass));
        solids.push(block((0.05, 31.95), (27.0, 29.95), slab, &gallery));
        solids.push(block((0.05, 31.95), (27.05, 27.15), rail, &glass));
        solids.push(block((29.0, 31.95), (3.05, 26.95), slab, &gallery));
        solids.push(block((29.05, 29.15), (3.05, 26.95), rail, &glass));
    }
    // A bridge across at the second floor, a glass lift tower, and a stair up to the first floor.
    solids.extend([
        block((14.0, 17.0), (3.05, 26.95), (8.65, 9.0), &gallery),
        block((14.0, 14.1), (3.05, 26.95), (9.03, 10.1), &glass),
        block((16.9, 17.0), (3.05, 26.95), (9.03, 10.1), &glass),
        block((26.0, 28.5), (20.0, 22.5), (0.03, 23.0), &glass),
        Prism {
            section: vec![(4.0, 0.03), (10.9, 0.03), (10.9, 4.45)],
            y: (3.2, 5.2),
            material: stair,
        },
    ]);
    // Three raised planting beds and the café's tables.
    for (x, y) in [
        ((7.0, 13.0), (20.0, 25.5)),
        ((17.0, 23.0), (20.0, 25.5)),
        ((7.0, 13.0), (6.5, 10.0)),
    ] {
        solids.push(block(x, y, (0.03, 0.5), &planter));
    }
    for (x, y) in [
        (18.0, 5.0),
        (20.5, 5.0),
        (23.0, 5.0),
        (25.5, 5.0),
        (18.0, 8.0),
        (20.5, 8.0),
        (23.0, 8.0),
        (25.5, 8.0),
    ] {
        solids.push(block((x, x + 0.8), (y, y + 0.8), (0.72, 0.76), &table));
    }
    Ok(space(
        boxed(size, &walls, floor, ceiling)?.with_solids(&solids)?,
        layout(size),
        10.0,
        "café seating, no people",
        reported(
            Decay::T30,
            mid((3.0, 5.0)),
            "estimate: no published measurement",
        ),
        vec![
            "a glass-roofed atrium 26 m high: five floors of galleries 3 m deep on three sides, open behind glass balustrades, their carpeted slabs as solids (carpet over the top's share of their faces); office and shop glazing behind",
            "a bridge across at the second floor, a glass lift tower, a stair to the first floor, three raised planting beds (the ballast row over their tops) and the café's tables, as solids; the café's padded chairs the medium seats row over a tenth of the floor",
            "glass walls and roof, sun louvres perforated metal",
        ],
    ))
}

pub fn parking_deck() -> Result<Space, Error> {
    const SLAB: f64 = 2.9;
    // The parked cars are solids now, out of the deck's blend.
    let floor = surface("deck", &[part(m::CONCRETE_FLOOR, 1.0, 0.0)])?;
    let parapet = surface("parapets", &[part(m::HARD, 1.0, 0.0)])?;
    let soffit = surface("slab soffit and services", &[relief(m::HARD, 1.0, 0.2)])?;
    let concrete = surface("columns and beams", &[part(m::HARD, 1.0, 0.0)])?;
    let cars = surface(
        "parked cars",
        &[part(m::GLASS, 0.3, 0.2), part(m::HARD, 0.7, 0.3)],
    )?;
    // Cross-section in (y, z): the deck, a parapet to 1.1 m and the opening above it on each side,
    // the slab over.
    let section = [
        ((0.0, 0.0), 1),
        ((40.0, 0.0), 2),
        ((40.0, 1.1), 0),
        ((40.0, SLAB), 3),
        ((0.0, SLAB), 0),
        ((0.0, 1.1), 2),
    ];
    let room = swept(
        Axis::X,
        &section,
        64.0,
        0,
        vec![Material::anechoic(), floor, parapet, soffit],
    )?;
    // Long-span downstand beams 0.7 deep along x every 8 m, on columns 0.5 m square in the gaps
    // between the noses of each double row of bays; both clear the deck and slab by 3 cm.
    let mut solids = Vec::new();
    for y in [8.0, 16.0, 24.0, 32.0] {
        solids.push(block(
            (0.1, 63.9),
            (y - 0.2, y + 0.2),
            (2.17, SLAB - 0.03),
            &concrete,
        ));
        for x in [16.0, 32.0, 48.0] {
            solids.push(block(
                (x - 0.25, x + 0.25),
                (y - 0.25, y + 0.25),
                (0.03, 2.14),
                &concrete,
            ));
        }
    }
    // Rows of bays 2.5 m wide run along y, the cars' length along x, nose to nose in double rows
    // between aisles 6.2 m wide. Each row: its rear (aisle) end, which way its noses point, and the
    // bays taken: 46 of 120.
    let rows: [(f64, f64, &[usize]); 8] = [
        (4.9, -1.0, &[0, 2, 3, 6, 9, 11, 13]),
        (11.1, 1.0, &[1, 2, 4, 7, 8, 12, 14]),
        (20.9, -1.0, &[0, 3, 5, 6, 10, 13]),
        (27.1, 1.0, &[2, 4, 5, 9, 11]),
        (36.9, -1.0, &[0, 1, 6, 7, 12, 14]),
        (43.1, 1.0, &[3, 4, 8, 10, 13]),
        (52.9, -1.0, &[1, 5, 6, 9, 11]),
        (59.1, 1.0, &[0, 2, 7, 8, 12]),
    ];
    for (rear, nose, bays) in rows {
        for &bay in bays {
            let y = 1.55 + 2.5 * bay as f64;
            solids.push(car(rear, nose, (y - 0.9, y + 0.9), &cars));
        }
    }
    Ok(space(
        room.with_solids(&solids)?,
        (
            sources(v(8.0, 20.0, 1.6), v(8.0, 17.0, 1.6), v(8.0, 23.0, 1.6)),
            // Both listeners stand in aisles: the release's spots fell inside rows of bays.
            positions(v(24.0, 19.0, 1.6), v(56.0, 21.5, 1.6)),
        ),
        4.0,
        "46 parked cars, about two in five bays",
        reported(
            Decay::T30,
            mid((1.0, 2.5)),
            "estimate: an open-sided deck, shorter than the enclosed car park's ≈ 3 s (research notes §18)",
        ),
        vec![
            "open on every side: above 1.1 m parapets along its length, and at both ends onto the ramps and the next bays; the openings absorb, standing for the air and the deck beyond",
            "long-span downstand beams 0.7 m deep every 8 m on twelve columns 0.5 m square, as solids; services on the soffit by depth",
            "46 parked cars in eight rows of bays as solids, each a side profile over its width, glass over 30 % of their faces; they scatter sound into the open sides, so the scene is diffuse",
        ],
    ))
}

/// A parked car for [`Room::with_solids`]: its side profile (bumpers, bonnet, windscreen, roof, rear
/// screen, boot), 4.4 m long and 1.45 m high over a 0.2 m ground clearance, swept over its width
/// `y`. Its rear is at x = `rear` and its nose points along `nose` (±1).
fn car(rear: f64, nose: f64, y: (f64, f64), material: &Material) -> Prism {
    const PROFILE: [(f64, f64); 7] = [
        (0.0, 0.2),
        (4.4, 0.2),
        (4.4, 0.7),
        (3.3, 0.95),
        (2.5, 1.45),
        (0.8, 1.45),
        (0.1, 1.0),
    ];
    Prism {
        section: PROFILE.iter().map(|&(s, z)| (rear + nose * s, z)).collect(),
        y,
        material: material.clone(),
    }
}

/// A floor-plan region for [`regions`]: a plan counter-clockwise seen from above, each point with
/// the material index of the wall that leaves it, and the region's floor, ceiling and height.
struct Plan {
    points: Vec<((f64, f64), usize)>,
    floor: usize,
    ceiling: usize,
    height: f64,
}

/// [`Room::stepped_regions`] with a material per wall rather than per region, so that one wall of a
/// region can be an opening: a ramp well's end onto the street, a stair well's top. Regions meet
/// vertex to vertex; a shared edge is open up to the lower region's ceiling, and above it the
/// taller region's wall takes that edge's material.
fn regions(plans: &[Plan], materials: Vec<Material>) -> Result<Room, Error> {
    let key = |p: (f64, f64)| ((p.0 * 1e9).round() as i64, (p.1 * 1e9).round() as i64);
    let mut edges = HashMap::new();
    let mut heights_at: HashMap<(i64, i64), Vec<f64>> = HashMap::new();
    for plan in plans {
        let n = plan.points.len();
        for i in 0..n {
            let (a, b) = (plan.points[i].0, plan.points[(i + 1) % n].0);
            edges.insert((key(a), key(b)), plan.height);
            heights_at.entry(key(a)).or_default().push(plan.height);
        }
    }
    let wall = |a: (f64, f64), b: (f64, f64), lo: f64, hi: f64| {
        let cuts = |p: (f64, f64)| {
            let mut c: Vec<f64> = heights_at[&key(p)]
                .iter()
                .copied()
                .filter(|&h| h > lo && h < hi)
                .collect();
            c.sort_by(f64::total_cmp);
            c.dedup();
            c
        };
        let mut out = vec![v(a.0, a.1, lo)];
        out.extend(cuts(a).into_iter().map(|h| v(a.0, a.1, h)));
        out.push(v(a.0, a.1, hi));
        out.push(v(b.0, b.1, hi));
        out.extend(cuts(b).into_iter().rev().map(|h| v(b.0, b.1, h)));
        out.push(v(b.0, b.1, lo));
        out
    };
    let mut faces = Vec::new();
    for plan in plans {
        let n = plan.points.len();
        let points: Vec<(f64, f64)> = plan.points.iter().map(|p| p.0).collect();
        faces.push((
            points.iter().map(|&(x, y)| v(x, y, 0.0)).collect(),
            plan.floor,
        ));
        faces.push((
            points
                .iter()
                .rev()
                .map(|&(x, y)| v(x, y, plan.height))
                .collect(),
            plan.ceiling,
        ));
        for i in 0..n {
            let (a, b) = (points[i], points[(i + 1) % n]);
            let bottom = match edges.get(&(key(b), key(a))) {
                Some(&other) if other >= plan.height => continue,
                Some(&other) => other,
                None => 0.0,
            };
            faces.push((wall(a, b, bottom, plan.height), plan.points[i].1));
        }
    }
    Room::new(faces, materials)
}

/// A box-shaped recess behind one face of a [`tunnel`]: a refuge niche, a lay-by, a shop front, a
/// stair well through a ceiling. The face swept from section edge `edge` is notched from its line
/// at the edge's start (`at_start`) or end point, over the run `x` and `reach` along the edge; the
/// recess goes `depth` behind the face. The face beside that line continues as the recess's side,
/// so a niche at a wall's foot has the floor's plane for its floor.
struct Recess {
    edge: usize,
    at_start: bool,
    x: (f64, f64),
    reach: f64,
    depth: f64,
    /// Material indices of the recess's back and of its other faces.
    back: usize,
    sides: usize,
}

/// A solid for [`tunnel`]: a section in (y, z), its run along x and its material index.
type AlongX = (Vec<(f64, f64)>, (f64, f64), usize);

/// A recess on a [`tunnel`] section point's line along x: its run, the face it notches, and the
/// notch's far point.
type Notch = (f64, f64, usize, (f64, f64));

/// A cross-section swept along x from 0 to `length`, as [`swept`] builds it (the section
/// counter-clockwise in (y, z), each point with the material of the edge leaving it, both ends
/// `ends`), with `recesses` cut into its faces and `solids` floating inside along x: jet fans,
/// ducts. Solids across x are added after, with [`Room::with_solids`].
fn tunnel(
    section: &[((f64, f64), usize)],
    length: f64,
    ends: usize,
    recesses: &[Recess],
    solids: &[AlongX],
    materials: Vec<Material>,
) -> Result<Room, Error> {
    let n = section.len();
    let point = |k: usize| section[k % n].0;
    let at = |x: f64, (y, z): (f64, f64)| v(x, y, z);
    let bad = |why: String| Error::InvalidGeometry(why);
    // Per section point, the features on its line along x: (x0, x1, notched face, notch's far point).
    let mut lines: Vec<Vec<Notch>> = vec![Vec::new(); n];
    let mut faces = Vec::new();
    for r in recesses {
        let (a, b) = (point(r.edge), point(r.edge + 1));
        let (p, other, line) = if r.at_start {
            (a, b, r.edge % n)
        } else {
            (b, a, (r.edge + 1) % n)
        };
        let len = (other.0 - p.0).hypot(other.1 - p.1);
        if !(r.reach > 0.0 && r.reach < len && r.depth > 0.0) {
            return Err(bad(format!("recess on edge {} overruns its face", r.edge)));
        }
        if !(0.0 < r.x.0 && r.x.0 < r.x.1 && r.x.1 < length) {
            return Err(bad(format!("recess on edge {} leaves the run", r.edge)));
        }
        let along = ((other.0 - p.0) / len, (other.1 - p.1) / len);
        let q = (p.0 + along.0 * r.reach, p.1 + along.1 * r.reach);
        // Behind the face: the right-hand normal of the counter-clockwise edge a → b.
        let edge_len = (b.0 - a.0).hypot(b.1 - a.1);
        let out = ((b.1 - a.1) / edge_len, -(b.0 - a.0) / edge_len);
        let behind = |s: (f64, f64)| (s.0 + out.0 * r.depth, s.1 + out.1 * r.depth);
        let (pd, qd) = (behind(p), behind(q));
        lines[line].push((r.x.0, r.x.1, r.edge % n, q));
        let (x0, x1) = r.x;
        let centre = at(0.5 * (x0 + x1), (0.5 * (p.0 + qd.0), 0.5 * (p.1 + qd.1)));
        for (quad, material) in [
            (vec![at(x0, p), at(x1, p), at(x1, pd), at(x0, pd)], r.sides),
            (vec![at(x0, q), at(x1, q), at(x1, qd), at(x0, qd)], r.sides),
            (vec![at(x0, pd), at(x1, pd), at(x1, qd), at(x0, qd)], r.back),
            (vec![at(x0, p), at(x0, q), at(x0, qd), at(x0, pd)], r.sides),
            (vec![at(x1, p), at(x1, q), at(x1, qd), at(x1, pd)], r.sides),
        ] {
            faces.push((facing(quad, centre), material));
        }
    }
    for features in &mut lines {
        features.sort_by(|a, b| a.0.total_cmp(&b.0));
        if features.windows(2).any(|w| w[1].0 <= w[0].1) {
            return Err(bad("recesses on one line overlap".into()));
        }
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, b) = (point(i), point(j));
        let mut quad = vec![at(0.0, a)];
        for &(x0, x1, owner, q) in &lines[i] {
            if owner == i {
                quad.extend([at(x0, a), at(x0, q), at(x1, q), at(x1, a)]);
            } else {
                quad.extend([at(x0, a), at(x1, a)]);
            }
        }
        quad.extend([at(length, a), at(length, b)]);
        for &(x0, x1, owner, q) in lines[j].iter().rev() {
            if owner == i {
                quad.extend([at(x1, b), at(x1, q), at(x0, q), at(x0, b)]);
            } else {
                quad.extend([at(x1, b), at(x0, b)]);
            }
        }
        quad.push(at(0.0, b));
        faces.push((quad, section[i].1));
    }
    faces.push((section.iter().map(|&(p, _)| at(0.0, p)).collect(), ends));
    faces.push((
        section.iter().rev().map(|&(p, _)| at(length, p)).collect(),
        ends,
    ));
    if solids.is_empty() {
        return Room::new(faces, materials);
    }
    // The solids float as with_solids' do: every corner inside and clear of every face, and no
    // two bounding boxes touching.
    let shell = Room::new(faces.clone(), materials.clone())?;
    let mut boxes: Vec<[f64; 6]> = Vec::new();
    for (k, (s, x, material)) in solids.iter().enumerate() {
        let mut b = [
            x.0,
            f64::INFINITY,
            f64::INFINITY,
            x.1,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for &(y, z) in s {
            for corner in [at(x.0, (y, z)), at(x.1, (y, z))] {
                if !shell.contains(corner) || shell.clearance(corner) < 0.02 {
                    return Err(bad(format!("solid {k} must float clear inside the tunnel")));
                }
            }
            b = [
                b[0],
                b[1].min(y),
                b[2].min(z),
                b[3],
                b[4].max(y),
                b[5].max(z),
            ];
        }
        if boxes
            .iter()
            .any(|o| (0..3).all(|d| b[d] <= o[d + 3] && o[d] <= b[d + 3]))
        {
            return Err(bad(format!("solid {k} touches another")));
        }
        boxes.push(b);
        faces.extend(solid_along_x(s, *x, *material));
    }
    Room::new(faces, materials)
}

/// The faces of a solid whose section in (y, z) is swept along x over `x`, turned out of it.
fn solid_along_x(
    section: &[(f64, f64)],
    x: (f64, f64),
    material: usize,
) -> Vec<(Vec<Vec3>, usize)> {
    let mut s = section.to_vec();
    let n = s.len();
    let twice_area: f64 = (0..n)
        .map(|i| s[i].0 * s[(i + 1) % n].1 - s[(i + 1) % n].0 * s[i].1)
        .sum();
    if twice_area < 0.0 {
        s.reverse();
    }
    let at = |x: f64, (y, z): (f64, f64)| v(x, y, z);
    let mut faces: Vec<(Vec<Vec3>, usize)> = (0..n)
        .map(|i| {
            let (a, b) = (s[i], s[(i + 1) % n]);
            (
                vec![at(x.0, b), at(x.1, b), at(x.1, a), at(x.0, a)],
                material,
            )
        })
        .collect();
    faces.push((s.iter().rev().map(|&p| at(x.0, p)).collect(), material));
    faces.push((s.iter().map(|&p| at(x.1, p)).collect(), material));
    faces
}

/// The quadrilateral `quad` wound so that its normal points toward `inside`.
fn facing(mut quad: Vec<Vec3>, inside: Vec3) -> Vec<Vec3> {
    let normal = (quad[2] - quad[0]).cross(quad[3] - quad[1]);
    let centre = (quad[0] + quad[1] + quad[2] + quad[3]) * 0.25;
    if normal.dot(inside - centre) < 0.0 {
        quad.reverse();
    }
    quad
}
