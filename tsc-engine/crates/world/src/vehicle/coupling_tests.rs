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
