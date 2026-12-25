# Blueprint classes found in asset `.bin` files

Status: stub (names and types only; meanings not yet described)
Generated from a census of shipped files; parent format: [bin-blueprint.md](bin-blueprint.md).
The game's own full list of classes and fields (431 classes) is in [blueprint-schema.md](blueprint-schema.md).
87 classes. "Files" = number seen (loose files and `.ap` contents), files over
1.5 MB skipped. A field is listed if it was seen at least once, so all are
potentially optional.

Legend: `name type`. `…` = container field (holds child objects or a list of
unnamed elements); `type[n]` = inline array of n; `ref` = reference to an object id
in the same file; `a/b` = both forms occur. `(blob)` = raw bytes.

| Class | Files | Top-level fields |
|---|---|---|
| `c2DMapBluePrint` | 3 | BGColour …; TrackDescriptor …; SignalDescriptor …; MilepostDescriptor …; AITrainDescriptor …; AICarriageDescriptor …; PlayerTrainDescriptor …; PlayerCarriageDescriptor …; DieselFuelPointDescriptor …; CoalFuelPointDescriptor …; ContainerPointDescriptor …; BulkFreightPointDescriptor …; WaterPointDescriptor …; AreaMarkerDescriptor …; PlatformMarkerDescriptor …; SidingMarkerDescriptor …; DestinationMarkerDescriptor …; PortalDescriptor …; JunctionDescriptor …; GradientEngineDescriptor …; ReversingPointDescriptor …; JctLineDescriptor …; StoppingPointDescriptor …; StopAtInstructionDescriptor …; PickUpPassengersInstructionDescriptor …; PickUpFuelOrFreightInstructionDescriptor …; ConsistOperationInstructionDescriptor …; WhistleSignDescriptor … |
| `cAnalogClockBlueprint` | 9 | Name string; BrowseInformation …; UpdateComponent …; PosOriComponent … |
| `cAnimProceduralSceneryBlueprint` | 67 | Name string; RenderComponent …; PosOriComponent … |
| `cAnimSceneryBlueprint` | 304 | Name string; BrowseInformation …; RenderComponent …; PosOriComponent …; ContainerComponent … |
| `cAnimSignalBlueprint` | 73 | Name string; BrowseInformation …; _posori …; _object …; _signal …; _script …; _container … |
| `cAssetBlockBlueprint` | 1 | Name string; BrowseInformation …; AssetBlockComponent …; PosOriComponent … |
| `cBogeyBlueprint` | 209 | WheelRadius f32; WheelGauge f32; Geometry string; Animation string; Powered string; SuspensionStiffness f32; SuspensionDamping f32; Axle …; PivotOffset … |
| `cBoxEntityBlueprint` | 1 | Name string; PosOriComponent …; BoxComponent … |
| `cCabCameraBlueprint` | 64 | Name string; RenderComponent …; UpdateComponent …; PosOriComponent … |
| `cCabOcclusionBlueprint` | 40 | Occlusion i32; OcclusionLFratio f32; OcclusionRoomRatio f32; OcclusionDirectRatio f32 |
| `cCinematicCameraBlueprint` | 1 | Name string; BrowseInformation …; PosOriComponent …; RenderComponent …; UpdateComponent … |
| `cCollisionVolumeBlueprint` | 1 | Name string; BrowseInformation …; PosOriComponent …; VolumeComponent … |
| `cConsistBlueprint` | 238 | ConsistEntry …; LocoName …; DisplayName …; EngineType string; EraStartYear u32; EraEndYear u32; DrivingEngineIndex u32; ValidBuildAndDriveRoutes …; DrivableConsist string; ConsistType string; HasPantograph string; Has3rdRailShoe string; Requires4thRail string |
| `cConsistFragmentBlueprint` | 60 | Name string; ConsistEntry … |
| `cCouplingCameraBlueprint` | 1 | Name string; RenderComponent …; UpdateComponent …; PosOriComponent … |
| `cCouplingTypeBlueprint` | 89 | UncoupledGeometry string; Bogey string; Strength f32; CouplingConnection …; Type string; Anim string; CoupledGeometry string; AsymmetricCoupling bool; Damping f32; ManualCoupling bool |
| `cDLCBlueprint` | 1 | Name string; DLC i32; EncryptionKey string; IBelongTo … |
| `cDecalBlueprint` | 11 | Name string; BrowseInformation …; DecalComponent …; PosOriComponent … |
| `cDerailmentCameraBlueprint` | 1 | Name string; RenderComponent …; UpdateComponent …; PosOriComponent …; ScriptComponent … |
| `cDigitalClockBlueprint` | 13 | Name string; BrowseInformation …; UpdateComponent …; PosOriComponent … |
| `cDriverBlueprint` | 10 | Name string; BrowseInformation …; RenderComponent …; PosOriComponent …; ContainerComponent … |
| `cEditCameraBlueprint` | 2 | Name string; RenderComponent …; UpdateComponent …; PosOriComponent … |
| `cEditorShapeBlueprint` | 10 | Name string; RenderComponent …; PosOriComponent … |
| `cEditorStoppingPointBlueprint` | 1 | Name string; BrowseInformation …; PosOriComponent …; RenderComponent …; StoppingPointComponent … |
| `cEmitterBlueprint` | 116 | Name string; BrowseInformation …; EmitterComponentBP …; PosOriComponent …; RenderComponent … |
| `cEngineBlueprint` | 330 | Name string; BrowseInformation …; RailVehicleComponent …; RenderComponent …; PosOriComponent …; EngineSimulationContainer …; ControlContainerComponent …; ContainerComponent …; ScriptComponent …; CargoComponent … |
| `cEngineSimBlueprint` | 41 | Name string; BrowseInformation …; EngineSimComponent …; ScriptComponent … |
| `cEngineSimSubSystemBlueprint` | 1 | Name string; BrowseInformation …; EngineSimSubComponent …; ScriptComponent … |
| `cExternalCameraBlueprint` | 2 | Name string; RenderComponent …; UpdateComponent …; PosOriComponent …; ScriptComponent … |
| `cFiremanBlueprint` | 1 | Name string; BrowseInformation …; RenderComponent …; PosOriComponent …; ContainerComponent … |
| `cFixedNetworkBlueprint` | 23 | Name string; BrowseInformation …; EditorGroundOffset f32; TrafficManagerBpID string; Render …; NetworkType string; ComponentType string; NumberOfTurntableConnections i32; NumberOfTraverserTracks i32; RoadJunctionSize f32; TurntableOrTraverserTrackLength f32; TraverserWidth f32; _posori …; _object …; _fixedNetwork …; ContainerComponent … |
| `cGPSMarkerSetBlueprint` | 9 | DisplayName …; FlagBlueprint …; NamedGPSMarkersFile …; SeriesColour …; SeriesMarkersFile … |
| `cGantryBlueprint` | 427 | Name string; BrowseInformation …; PosOriComponent …; RenderComponent …; ContainerComponent …; CollisionComponent …; GantryComponent … |
| `cGizmoBlueprint` | 1 | Name string; GizmoComponent …; RenderComponent …; PosOriComponent … |
| `cHeadLightBlueprint` | 18 | Name string; BrowseInformation …; RenderComponent …; PosOriComponent …; LightComponent …; HeadLightFlareComponent … |
| `cHeadOutCameraBlueprint` | 34 | Name string; RenderComponent …; UpdateComponent …; PosOriComponent … |
| `cInputMapperBlueprint` | 33 | RemapperName string; Map …; MapItem … |
| `cIrregularAssetBlockBlueprint` | 1 | Name string; BrowseInformation …; AssetBlockComponent …; PosOriComponent … |
| `cLevelCrossingBlueprint` | 7 | Name string; BrowseInformation …; PosOriComponentBP …; SceneryComponentBP …; LevelCrossingComponentBP …; ContainerComponentBP …; ScriptComponentBP … |
| `cLoftSectionBlueprint` | 168 | DisplayName …; EditorGroundOffset f32; TrafficManagerBpID string; Render …; CanEditWidth string; MinimumWidth f32; MaximumWidth f32; Category string; BoundingBox … |
| `cMarkerBoardBlueprint` | 32 | Name string; BrowseInformation …; RenderComponent …; PosOriComponent …; ContainerComponent …; CollisionComponent …; MarkerComponent … |
| `cMetadataBlueprint` | 18 | MetaData … |
| `cMilepostBlueprint` | 11 | Name string; BrowseInformation …; _posori …; _object …; _milepost …; _container … |
| `cNamedTextureSetBlueprint` | 178 | Name string; TextureEntry … |
| `cNetworkPropertyResourceManagerBlueprint` | 1 | Unspecified string; TextureUp string; TextureDown string; TextureBoth string; TextureForwardArrow string; TextureBackwardArrow string; TextureDoubleArrow string; TextureCross string; TextureLineTypeMain string; TextureLineTypeYard string; TextureLineTypePassenger string; TextureLineTypeFreight string; PrimarySpeedIndicator string; TextureUnelectrified string; TextureFourthRail string; TextureThirdRail string; TextureOverheadWires string; TextureFlat string; TextureTilty string; UnevennessColourZeroPrecent …; UnevennessColourHundredPrecent …; TrackSpeedLimitTexture … |
| `cOcclusionVolumeBlueprint` | 2 | Name string; BrowseInformation …; PosOriComponent …; VolumeComponent …; LightOcclusionVolumeComponent … |
| `cPlatformCharactersBlueprint` | 8 | AudioControl string; PlatformCharacters …; PopulationDensity … |
| `cPlatformGateBlueprint` | 4 | Name string; BrowseInformation …; PosOriComponentBP …; SceneryComponentBP …; PlatformGateComponentBP …; ContainerComponentBP … |
| `cPlatformSectionBlueprint` | 66 | DisplayName …; EditorGroundOffset f32; TrafficManagerBpID string; Render …; CanEditWidth string; MinimumWidth f32; MaximumWidth f32; Category string; BoundingBox …; PlatformCharacter …; EntrancePointSpacing f32; EntrancePointOffset f32; WaitingPointSpacing f32; WaitingPointOffset f32; ExitPointSpacing f32; ExitPointOffset f32; LoadingTimeSeconds f32 |
| `cPointLightBlueprint` | 99 | Name string; BrowseInformation …; RenderComponent …; PosOriComponent …; LightComponent … |
| `cPortalBlueprint` | 1 | Name string; BrowseInformation …; PosOri …; Render …; Portal …; ContainerComponent … |
| `cProceduralShapeBlueprint` | 74 | Name string; RenderComponent …; PosOriComponent …; ContainerComponent … |
| `cReverbEffectBlueprint` | 21 | SendLevel i32; EnvironmentSize f32; EnvironmentDiffusion f32; Room i32; RoomHF i32; RoomLF i32; DecayTime f32; DecayHFratio f32; DecayLFratio f32; Reflections i32; ReflectionsDelay f32; ReflectionsPanX f32; ReflectionsPanY f32; ReflectionsPanZ f32; Reverb i32; ReverbDelay f32; ReverbPanX f32; ReverbPanY f32; ReverbPanZ f32; EchoTime f32; EchoDepth f32; ModulationTime f32; ModulationDepth f32; AirAbsorptionHF f32; HFreference f32; LFreference f32; RoomRollOffFactor f32; DecayTimeScale bool; ReflectionsScale bool; ReflectionsDelayScale bool; ReverbScale bool; ReverbDelayScale bool; EchoTimeScale bool; ModulationTimeScale bool; ReverbDecayHFlimit bool |
| `cRoadSectionBlueprint` | 85 | DisplayName …; EditorGroundOffset f32; TrafficManagerBpID string; Render …; BoundingBox … |
| `cRouteBlueprint` | 12 | BrowseFiltering …; BrowseImageTextureID string; DisplayName …; RouteIntroDescriptionFilename string; OriginLongitude f64; OriginLatitude f64; TimetableTolerance f64; Skies …; TextureID string; BackgroundFilePath string; WeatherBlueprint …; TerrainBlueprint …; MapBlueprint …; SpringCubeTextureID string; SummerCubeTextureID string; AutumnCubeTextureID string; WinterCubeTextureID string; EditCameraBlueprint …; ExternalCameraBlueprint …; TracksideCameraBlueprint …; CouplingCameraBlueprint …; YardCameraBlueprint …; DerailmentCameraBlueprint … |
| `cScenarioGizmoBlueprint` | 6 | Name string; DisplayName …; RenderComponent …; PosOriComponent …; ScriptComponent …; ScenarioClass string |
| `cScenarioSceneryBlueprint` | 1 | Name string; BrowseInformation …; PosOriComponent …; RenderComponent …; ContainerComponent … |
| `cSceneryBlueprint` | 2699 | Name string; BrowseInformation …; RenderComponent …; PosOriComponent …; ContainerComponent …; CollisionComponent … |
| `cScenerySnapPointBlueprint` | 3 | Name string; ScenerySnapComponent …; PosOriComponent … |
| `cScriptableSceneryBlueprint` | 7 | Name string; BrowseInformation …; RenderComponent …; PosOriComponent …; ScriptComponent … |
| `cShapeViewerCameraBlueprint` | 1 | Name string; RenderComponent …; UpdateComponent …; PosOriComponent … |
| `cSignalBlueprint` | 1187 | Name string; BrowseInformation …; _posori …; _object …; _signal …; _script …; _container … |
| `cSilverLiningWeatherBlueprint` | 15 | DisplayName …; WeatherType …; WeatherTransition …; WeatherArchetype string; TerrainShadows string; FogOverrideEnabled string; FogColour …; FogEnd f32; TimeZoneOverrideEnabled string; GMTOffset f32; DSTOffset f32; AudioControlOverrideEnabled string; AudioControl string; NearClipAdjustment f32 |
| `cSkyInfoBP` | 26 | Season string; SkyTimeInfo …; StartingTime …; TimeScaler i32; skyDomeMesh string; skyDomeTex string; SunTexture string; MoonTexture string; NumberOfMoonPhases u32; SunRadius f32; MoonRadius f32; SunScaleVal f32; MoonScaleVal f32; BreakOfDawnTOD …; DawnTOD …; MorningTOD …; NoonTOD …; EarlyEveningTOD …; DuskTOD …; NightTOD …; MidnightTOD … |
| `cSoundBlueprint` | 497 | Name string; BrowseInformation …; SoundComponent …; PosOriComponent …; EditorRenderComponent …; EditorRenderData … |
| `cSpawnPointBlueprint` | 3 | Name string; BrowseInformation …; PosOri …; Render …; SpawnPoint … |
| `cSpeedLimitSignBlueprint` | 64 | Name string; BrowseInformation …; _posori …; _object …; _speedLimitSign …; _container … |
| `cSpotLightBlueprint` | 53 | Name string; BrowseInformation …; RenderComponent …; PosOriComponent …; LightComponent … |
| `cTenderBlueprint` | 11 | Name string; BrowseInformation …; RailVehicleComponent …; RenderComponent …; PosOriComponent …; CargoComponent …; ContainerComponent …; ScriptComponent … |
| `cTerrainTextureBluePrint` | 7 | MixTex …; DistantTerrainColour …; WinterDistantTerrainColour …; LowGroundTextureIndex u32; MidGroundTextureIndex u32; HighGroundTextureIndex u32; RockTextureIndex u32; LowToMidHeightPoint f32; LowToMidThreshold f32; MidToHighHeightPoint f32; MidToHighThreshold f32; RockGradient f32; RockThreshold f32; ShadowTextureScaleFactor f32; ProceduralFloraTextureID string |
| `cTexturedBlockBlueprint` | 1 | Name string; BrowseInformation …; PosOriComponent …; TexturedBlockComponent … |
| `cTrackGantrySetBlueprint` | 2 | Name string; BrowseInformation …; TrackGantries … |
| `cTrackGantrySetBlueprint2` | 8 | Name string; BrowseInformation …; DistanceBetweenGantriesMin f32; DistanceBetweenGantriesMax f32; StaggerOnStraight f32; MaxStaggerOnCurve f32; StartEndGantryBlueprintID …; TrackGantries … |
| `cTrackMarkerAreaBlueprint` | 1 | Name string; BrowseInformation …; DecalComponent …; PosOriComponent … |
| `cTrackMarkerBlueprint` | 3 | Name string; BrowseInformation …; _posori …; _object …; _TrackMarker … |
| `cTrackRulesBlueprint` | 19 | TrackTypes …; DefaultTrackType …; DefaultLineType …; DefaultSpeedLimit …; DefaultLineDirection …; DefaultElectrification …; DefaultSCollision …; DefaultSuperelevation …; DefaultRideQuality …; GradientValue string; SpeedUnitValue string; TrackGauge f32; ParallelDistance f32; MainLineTrackLimits …; YardTrackLimits …; PassengerTrackLimits …; FreightTrackLimits …; SuperElevation f32; CatenaryBlueprint …; ThirdRailBlueprint …; FourthRailBlueprint …; ManualJunctionEntity …; AutomaticJunctionEntity …; TrackSpeedLimitColours …; BrowseInformation … |
| `cTrackSectionBlueprint` | 35 | DisplayName …; EditorGroundOffset f32; isTunnel bool; Render …; JunctionProperties …; BedRumbleSounds …; DefaultBedRumbleSound …; BoundingBox … |
| `cTrackSideCameraBlueprint` | 1 | Name string; RenderComponent …; UpdateComponent …; PosOriComponent … |
| `cTrackSoundBlueprint` | 135 | RumbleAudioControlName string; TingleAudioControlName string; JunctionAudioControlName string; DerailmentAudioControlName string; ReverbEffect …; DistancebetweenJoints f32; JunctionClatterDistance f32; IsTunnel bool; BrowseInformation …; Colour … |
| `cTrafficControllerBlueprint` | 41 | LaneProp …; VehicleModel …; _eNetworkType string; _fLaneWidth f32; _eLaneDirection string; _fElevation f32; _eSpeedType string; _iDensity i32; _fReleaseIntHeavyTraffic f32; _fReleaseIntLightTraffic f32; _fReleaseIntVeryLightTraffic f32; AudioControl string; MaxSounds i32; Delay f32; DelayVariation f32; BrowseInformation … |
| `cTransferPointBlueprint` | 20 | Name string; BrowseInformation …; RenderComponent …; TransferPointComponent …; PosOriComponent …; ContainerComponent … |
| `cTunnelBlueprint` | 4 | Name string; BrowseInformation …; TunnelComponent …; PosOriComponent … |
| `cVehiclePropBlueprint` | 73 | BrowseInformation …; GeometryID string; Palettised bool; iPopulationDensity i32; iLaneChangeProb i32; fVehicleLength f32; fTopSpeed f32; AudioControl string |
| `cWagonBlueprint` | 174 | Name string; BrowseInformation …; RailVehicleComponent …; RenderComponent …; PosOriComponent …; ControlContainerComponent …; CargoComponent …; ContainerComponent …; ScriptComponent … |
| `cWaterBlueprint` | 6 | Name string; BrowseInformation …; WaterComponent …; PosOriComponent … |
| `cWeatherPatternBP` | 109 | DisplayName …; WeatherTypeClear …; WeatherTypeOvercast …; WeatherTypeRain …; WeatherTypeStorm …; PrecipitationRain …; PrecipitationSleet …; PrecipitationHail …; PrecipitationSnow …; CloudClear …; CloudOvercast …; CloudRain …; CloudStorm …; WeatherEvent …; Name string; AudioControl string |
| `cYardCameraBlueprint` | 1 | Name string; RenderComponent …; UpdateComponent …; PosOriComponent …; ScriptComponent … |
