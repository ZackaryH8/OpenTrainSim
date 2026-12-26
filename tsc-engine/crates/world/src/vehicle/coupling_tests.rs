//! Tests of reading coupling blueprints.

use super::*;
#[test]
#[ignore = "needs the game's files"]
fn reads_the_156_couplings() {
    let r = crate::install_dir().join("Assets/AP/Class156Pack01/RailVehicles/Diesel");
    let r = r.display();
    let v = VehicleBlueprint::read(
        &std::fs::read(format!("{r}/Liveries/Northern_Spirit/156_DMSA.bin")).unwrap(),
    )
    .unwrap();
    let front = v.couplings[0].as_ref().unwrap();
    assert_eq!(&front.pivot[12..15], &[0.0, 0.910359, 10.0462]);
    let rear = v.couplings[1].as_ref().unwrap();
    assert_eq!(rear.pivot[0], -1.0);
    let c = CouplingBlueprint::read(
        &std::fs::read(format!(
            "{r}/CommonResource/Couplers/automatic_default_coupling.bin"
        ))
        .unwrap(),
    )
    .unwrap();
    assert!(c.uncoupled.ends_with("automatic_uncoupled"));
    assert_eq!(c.connections[0].pivot, CouplingPivot::MidPoint);
    assert_eq!(c.connections[0].kind, "automatic");
}

fn coupling(connections: &str) -> CouplingBlueprint {
    let xml = format!(
        r#"<cBlueprintLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta"><Blueprint>
        <cCouplingTypeBlueprint><CouplingConnection>{connections}</CouplingConnection>
        </cCouplingTypeBlueprint></Blueprint></cBlueprintLoader>"#
    );
    CouplingBlueprint::read(xml.as_bytes()).unwrap()
}

fn connection(kind: &str, max: f32) -> String {
    format!(
        r#"<cCouplingConnectionBlueprint><Type d:type="cDeltaString">{kind}</Type>
        <MaxDistance d:type="sFloat32">{max}</MaxDistance>
        <ManualCoupling d:type="bool">1</ManualCoupling></cCouplingConnectionBlueprint>"#
    )
}

#[test]
fn a_joint_keeps_the_games_defaults_for_what_is_missing() {
    let read = coupling(&connection("3link", 0.03));
    assert!(read.connections[0].manual);
    let expected = Joint {
        max: 0.03,
        ..Joint::default()
    };
    assert_eq!(read.connections[0].joint, expected);
}

#[test]
fn the_joint_is_the_front_couplings_first_matching_connection() {
    let both = coupling(&(connection("buckeye", 0.01) + &connection("3Link", 0.02)));
    let link = coupling(&connection("3link", 0.03));
    let bar = coupling(&connection("bar", 0.04));
    let none = coupling("");
    let max = |front, behind| Joint::between(front, behind).max;
    assert_eq!(max(Some(&both), Some(&link)), 0.02);
    assert_eq!(max(Some(&link), Some(&both)), 0.03);
    // No type in common: the front one's first, or else the first behind.
    assert_eq!(max(Some(&both), Some(&bar)), 0.01);
    assert_eq!(max(Some(&none), Some(&bar)), 0.04);
    assert_eq!(max(None, Some(&bar)), 0.04);
    assert_eq!(Joint::between(None, Some(&none)), Joint::default());
}

#[test]
fn couplings_join_by_type_whatever_the_case() {
    use Compatibility::{Automatic, Manual, None as Never};
    let hand = |kind: &str| connection(kind, 0.05);
    let own = |kind: &str| hand(kind).replace(">1</ManualCoupling>", ">0</ManualCoupling>");
    let between =
        |a: &str, b: &str| Compatibility::between(Some(&coupling(a)), Some(&coupling(b)), false);
    assert_eq!(between(&own("Automatic"), &own("automatic")), Automatic);
    assert_eq!(between(&own("automatic"), &own("buckeye")), Never);
    // One that is joined by hand is enough.
    assert_eq!(between(&hand("3link"), &own("3LINK")), Manual);
    assert_eq!(between(&own("3link"), &hand("3LINK")), Manual);
    // The first pair decides.
    let both = own("buckeye") + &hand("3link");
    assert_eq!(between(&both, &hand("3link")), Manual);
    assert_eq!(between(&both, &own("buckeye")), Automatic);
    // Nothing listed fits nothing, but a vehicle with no coupling at all joins.
    assert_eq!(between("", &own("automatic")), Never);
    assert_eq!(
        Compatibility::between(None, Some(&coupling(&hand("3link"))), false),
        Automatic
    );
    // Told to take any types, the first connection of each decides.
    let any =
        |a: &str, b: &str| Compatibility::between(Some(&coupling(a)), Some(&coupling(b)), true);
    assert_eq!(any(&own("automatic"), &own("buckeye")), Automatic);
    assert_eq!(any(&own("automatic"), &hand("3link")), Manual);
    assert_eq!(any("", &own("automatic")), Never);
}

#[test]
fn only_a_lone_bar_is_never_undone() {
    assert!(coupling(&connection("BAR", 0.0)).is_fixed());
    assert!(!coupling(&connection("3link", 0.0)).is_fixed());
    assert!(!coupling(&(connection("bar", 0.0) + &connection("3link", 0.0))).is_fixed());
    assert!(!coupling("").is_fixed());
}
