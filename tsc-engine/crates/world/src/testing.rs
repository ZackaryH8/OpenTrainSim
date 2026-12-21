//! Builds the XML form of small files.

pub fn records(content: &str) -> String {
    format!(
        r#"<cRecordSet xmlns:d="http://www.kuju.com/TnT/2003/Delta"><Record>{content}</Record></cRecordSet>"#
    )
}

pub fn guid(first: u64) -> String {
    format!(
        r#"<cGUID><UUID><e d:type="sUInt64">{first}</e><e d:type="sUInt64">0</e></UUID></cGUID>"#
    )
}

pub fn far_vector(tile: [i32; 2], offset: [f32; 2]) -> String {
    let axis = |i: usize| {
        format!(
            r#"<c><RouteCoordinate><r><Distance d:type="sInt32">{}</Distance></r></RouteCoordinate>
            <TileCoordinate><t><Distance d:type="sFloat32">{}</Distance></t></TileCoordinate></c>"#,
            tile[i], offset[i]
        )
    };
    format!(
        "<cFarVector2><X>{}</X><Z>{}</Z></cFarVector2>",
        axis(0),
        axis(1)
    )
}

pub fn floats(name: &str, values: &[f32]) -> String {
    let values: Vec<_> = values.iter().map(f32::to_string).collect();
    format!(
        r#"<{name} d:numElements="{}" d:elementType="sFloat32">{}</{name}>"#,
        values.len(),
        values.join(" ")
    )
}

/// An entity with id 5.
pub fn entity(components: &str) -> String {
    format!(
        r#"<cOwnedEntity d:id="99"><Component>{components}</Component>
        <BlueprintID><a><BlueprintSetID><s><Provider>P</Provider><Product>Q</Product></s>
        </BlueprintSetID><BlueprintID>a\b.xml</BlueprintID></a></BlueprintID>
        <ReskinBlueprintID><a><BlueprintSetID><s><Provider></Provider><Product></Product></s>
        </BlueprintSetID><BlueprintID></BlueprintID></a></ReskinBlueprintID>
        <Name>Thing</Name><EntityID>{}</EntityID></cOwnedEntity>"#,
        guid(5)
    )
}
