# Nested classes found in `.bin` files

Status: stub (names and types only)
Every object class seen inside `.bin` files that is not itself a blueprint root
([blueprint-classes.md](blueprint-classes.md)). 337 classes, from the same census
(files over 1.5 MB skipped; route `Scenery/` tiles sampled 1 in 4).
All of these are visible to any user through the shipped XML converter.

Legend: `name type`. `…` = container field (holds child objects or a list of
unnamed elements); `type[n]` = inline array of n; `ref` = reference to an object id
in the same file; `a/b` = both forms occur. `(blob)` = raw bytes.

| Class | Fields |
|---|---|
| `DispatcherV1::cDeltaSerializedConsistLocation` | DirectionOfTravel …; Direction …; Position …; RibbonGUID … |
| `DispatcherV1::cDeltaSerializedDestination` | DisplayName string; DestinationMarker string; Location … |
| `DispatcherV1::cDeltaSerializedDriverState` | ConsistLength f32; InstructionDuration f32; Performance f32; TargetSpeed f32; InitialSpeed f32; Acceleration f32; Deceleration f32; TopSpeed f32; ReversingAllowed bool; StartInAPortal bool; EndInAPortal bool; TrainType string; TrainPower string |
| `DispatcherV1::cDeltaSerializedPathFollower` | LastJunctionForceTime f32; Time f32; Direction …; CurrentDistance …; CurrentSpeed f32; DistanceMoved f64; ReachedDest bool; PathStarted bool; CurrentNodeIndex i32 |
| `DispatcherV1::cDeltaSerializedPathRequest` | PathRequestIndex i32; PathingState string; Destination …; DriverState … |
| `DispatcherV1::cDeltaSerializedPathRequestChain` | PathingState string; Priority f32; StartTime f32; LogRequest bool; PathOnly bool; PathRequest … |
| `DispatcherV1::cDeltaSerializedSearchPath` | Node …; DriverState … |
| `DispatcherV1::cDeltaSerializedSearchPathNode` | DistanceAhead …; EntryTime f32; ExitTime f32; RibbonGUID …; RibbonPosition …; RibbonDirection …; DirectionOfTravel …; Speed f32; TargetSpeed f32; MaxSpeed f32; Priority f32; FrontNode bool; EndNode bool; FixedOccupation bool; ReversingPoint bool; Ancillary bool; FrontOfTrainPoint bool; SignalPosition …; OccupationEdgeNode bool; HasOccupationNode bool; LegallyOwnedTime f32; OccupationRef i32 |
| `EngineSimulation::cBaseAirBrakeBlueprint::cAuxiliaryBraking` | MaxChargingRate f32; MaxReservoirPressure f32 |
| `EngineSimulation::cBaseAirBrakeBlueprint::cEmergencyBraking` | TriggerRate f32; ReservoirPressure f32; ReservoirCapacity f32; ReservoirVolumeMultiplier f32; ApplicationRate f32; ChargeRate f32 |
| `EngineSimulation::cBrakeAirSystemBlueprint` | HasLowPressureTest string; MinAirPressure f32; CutOutPressure f32; RestartPressure f32; ReservoirVolume f32; MainResMaxAirPressure f32; Compressor …; Exhauster … |
| `EngineSimulation::cBrakeControlBlueprint` | CabControlName string; MaxQuickReleaseRate f32; EmergencyApplicationRate f32; MinimumReductionPressure f32; FullServicePressureDrop f32; MaxPressureDropInNormalApplication f32; MinContinuousServiceReleaseRate f32 |
| `EngineSimulation::cBrakeDistributorBlueprint` | NormalFullReleasePressure f32; FullServicePressure f32; TrainPipeControlRatio f32; MaxEmergencyResPressure f32; MaxAuxResPressure f32; EmergencyApplicationPressure f32 |
| `EngineSimulation::cCompressorBlueprint` | Type string; PowerRating f32 |
| `EngineSimulation::cDieselElectricPowerUnitBlueprint` | IdleRpm f32; MaxRpm f32; MaxRpmChangePerSecond f32; MaxPowerAtRail f32; ThrottleSettleTime f32; AudioRpmAttackTime f32; AudioRpmHoldTime f32; AudioRpmReleaseTime f32; GearBox …; ActivationSpeed f32 |
| `EngineSimulation::cDieselElectricSubSystemBlueprint` | Name string; LocoBrakeAssembly …; TrainBrakeAssembly …; MaxPower f32; MaxForce f32; Has3rdRailPowerSupply string; Requires4thRail string; MaxSpeed f32; StartupTime f32; ShutdownTime f32; TractiveForceVSpeed …; TractiveEffortVThrottle …; AntiSlipBrakeCylinderPressure f32; HasThyristorControl string; QuickPowerOffAtZeroThrottle string; SlowSpeedFittedPresent string; SlowSpeedFittedSpeedLimit f32; CylinderPressureForBrakeToCutPower f32; MaxContinuousForce f32; AirSystem …; DynamicBrakesSystem …; DieselUsedPerHourAtMaxPower f32; DieselUsedPerHourAtIdle f32; TimeToGetToMaxForce f32; MaxCurrent f32; OverloadCurrent f32; FieldDivert …; TractiveEffortVFieldDivertProportion …; PowerUnit … |
| `EngineSimulation::cDieselElectricSubSystemBlueprint::cFieldDivert` | SpeedToActivate f32; MaxCurrentToActivate f32 |
| `EngineSimulation::cDieselGearedPowerUnitBlueprint` | IdleRpm f32; MaxRpm f32; MaxRpmChangePerSecond f32; MaxPowerAtRail f32; ThrottleSettleTime f32; AudioRpmAttackTime f32; AudioRpmHoldTime f32; AudioRpmReleaseTime f32; GearBox … |
| `EngineSimulation::cDieselHydraulicSubSystemBlueprint` | Name string; LocoBrakeAssembly …; TrainBrakeAssembly …; MaxPower f32; MaxForce f32; Has3rdRailPowerSupply string; Requires4thRail string; MaxSpeed f32; StartupTime f32; ShutdownTime f32; TractiveForceVSpeed …; TractiveEffortVThrottle …; AntiSlipBrakeCylinderPressure f32; HasThyristorControl string; QuickPowerOffAtZeroThrottle string; SlowSpeedFittedPresent string; SlowSpeedFittedSpeedLimit f32; CylinderPressureForBrakeToCutPower f32; MaxContinuousForce f32; AirSystem …; DynamicBrakesSystem …; DieselUsedPerHourAtMaxPower f32; DieselUsedPerHourAtIdle f32; TimeToGetToMaxForce f32; TractiveEffortVsGearProportion …; PowerUnit … |
| `EngineSimulation::cDieselMechanicalSubSystemBlueprint` | Name string; LocoBrakeAssembly …; TrainBrakeAssembly …; MaxPower f32; MaxForce f32; Has3rdRailPowerSupply string; Requires4thRail string; MaxSpeed f32; StartupTime f32; ShutdownTime f32; TractiveForceVSpeed …; TractiveEffortVThrottle …; AntiSlipBrakeCylinderPressure f32; HasThyristorControl string; QuickPowerOffAtZeroThrottle string; SlowSpeedFittedPresent string; SlowSpeedFittedSpeedLimit f32; CylinderPressureForBrakeToCutPower f32; MaxContinuousForce f32; AirSystem …; DynamicBrakesSystem …; DieselUsedPerHourAtMaxPower f32; DieselUsedPerHourAtIdle f32; TimeToGetToMaxForce f32; TractiveEffortVsGearProportion …; PowerUnit … |
| `EngineSimulation::cDynamicBrakeBlueprint` | DelayBeforeEngaging f32; MaxEffectiveSpeed f32; AutomaticCutInSpeed f32; MinimumUsableSpeed f32; MaxForce f32; MaxResistorCurrent f32; BrakeEffortVsSpeed …; CausesAutoBailOff string |
| `EngineSimulation::cElectricSubSystemBlueprint` | Name string; LocoBrakeAssembly …; TrainBrakeAssembly …; MaxPower f32; MaxForce f32; Has3rdRailPowerSupply string; Requires4thRail string; MaxSpeed f32; StartupTime f32; ShutdownTime f32; TractiveForceVSpeed …; TractiveEffortVThrottle …; AntiSlipBrakeCylinderPressure f32; HasThyristorControl string; QuickPowerOffAtZeroThrottle string; SlowSpeedFittedPresent string; SlowSpeedFittedSpeedLimit f32; CylinderPressureForBrakeToCutPower f32; MaxContinuousForce f32; AirSystem …; DynamicBrakesSystem …; HasVentilator string; HasPantograph string; OverloadCurrent f32; MaxCurrent f32 |
| `EngineSimulation::cEngineSimGearboxBlueprint` | Gear …; EngineBraking string; CoastingResistance f32; ForceForEngineSlowing f32; Automatic string; EngineBrakingForce f32; ChangeUpPoint f32; ChangeDownPoint f32 |
| `EngineSimulation::cEngineSimGearboxBlueprint::cEngineSimGear` | DirectDrive string; MaxSpeed f32; MaximumTractiveEffort f32 |
| `EngineSimulation::cExhausterBlueprint` | IsElectric string; PowerRating f32; SpeedUpPowerRating f32 |
| `EngineSimulation::cHandbrake` | MaxForce f32 |
| `EngineSimulation::cLocoOnlyAirBrakeBlueprint` | BrakeType … |
| `EngineSimulation::cLocoOnlyAirBrakeDataBlueprint` | EquipmentType string; MaxForcePercentOfVehicleWeight f32; Control …; Handbrake …; GraduatedRelease string; ProportionalBrake string; MaxReleaseRate f32; MaxApplicationRate f32; MaxCylinderPressure f32; PressureForMaxForce f32; MaxSystemPressure f32; MinSystemPressure f32 |
| `EngineSimulation::cLocoOnlyVacuumBrakeBlueprint` | BrakeType … |
| `EngineSimulation::cLocoOnlyVacuumBrakeDataBlueprint` | EquipmentType string; MaxForcePercentOfVehicleWeight f32; Control …; Handbrake …; MaxReleaseRate f32; MaxApplicationRate f32; MaxCylinderPressure f32; PressureForMaxForce f32; MaxSystemPressure f32; MinSystemPressure f32; ProportionalBrake string |
| `EngineSimulation::cSteamBlowerBlueprint` | EffectExponent f32; EfficiencyExponent f32; MaxSteamUsageRate f32; ProportionOfBlastEffect f32 |
| `EngineSimulation::cSteamBoilerBlueprint` | Volume f32; MaxPressure f32; ExhaustLimit f32; BlastExponent f32; MaxOutput f32; DraftingEffect f32; Effectiveness f32; MaxWaterHeightMultiple f32; MinPrimingLevel f32; PrimingFactor f32; PrimingReductionWithCylinderCocksOpen f32; PrimingPowerLossProportion f32; MaxWaterMass f32; PrimingWaterUsageIncreaseProportion f32; Superheater f32; Responsiveness f32; Length f32; GaugeHeight f32; SafetyValve … |
| `EngineSimulation::cSteamCompressorEjectorBlueprint` | HasLowPressureTest string; MinAirPressure f32; CutOutPressure f32; RestartPressure f32; ReservoirVolume f32; MainResMaxAirPressure f32; Compressor …; SmallEjector …; LargeEjector …; VacuumPump …; CompressorSteamUsageRate f32 |
| `EngineSimulation::cSteamCompressorEjectorBlueprint::cSteamEjector` | Present string; VacuumCreationRate f32; MinBoilerPressureForMaxVacuum f32; BoilerPressureForZeroVacuum f32; SteamUsageRate f32 |
| `EngineSimulation::cSteamCompressorEjectorBlueprint::cSteamVacuumPump` | Present string; SpeedOfMaxEffect f32; Power f32 |
| `EngineSimulation::cSteamCylinderBlueprint` | CylinderCocksPowerEfficiency f32; AutomatedCylinderCocks string; NumCylinders u32; NumStrokes u32; Stroke f32; Diameter f32; Effectivity f32 |
| `EngineSimulation::cSteamFireboxBlueprint` | ConditionChangeVsTemp …; BurnRateVsSteamUsageRate …; MinTemp f32; MaxTemp f32; MaxFuelMass f32; IdealFuelMass f32; IdleFuelMass f32; GrateLimit f32; BasicCoalUsageRate f32; ManuallyStoked string; MinStokingRate f32; MaxStokingRate f32; MinStokingRateSteamUsage f32; MaxStokingRateSteamUsage f32; MinOperatingPressureForStoker f32; SmokePerPoundOfFuel f32; MaxSmokeRate f32; TestForBlowback string |
| `EngineSimulation::cSteamGeneratorBlueprint` | Present string; MinWorkingPressure f32; SteamUsageRate f32 |
| `EngineSimulation::cSteamHeatingBlueprint` | Present string; MaxPressure f32; MaxSupplyRate f32; FuelBurnRate f32 |
| `EngineSimulation::cSteamInjectorBlueprint` | Type string; MinBoilerPressure f32; MinInjectorProportion f32; MaxInjectorProportion f32; Size u32; FeedRateMulitplier f32; PrimingFailureLevel f32; SteamUsageMultiplier f32 |
| `EngineSimulation::cSteamRegulatorBlueprint` | Type string; SecondValveStartPos f32; PilotValveFullOpening f32; MainValveInitialOpening f32 |
| `EngineSimulation::cSteamSafetyValve` | PressureForOpen f32; PressureForClose f32; SteamUsage f32 |
| `EngineSimulation::cSteamSubSystemBlueprint` | Name string; LocoBrakeAssembly …; TrainBrakeAssembly …; MaxPower f32; MaxForce f32; Has3rdRailPowerSupply string; Requires4thRail string; MaxSpeed f32; StartupTime f32; ShutdownTime f32; Injector …; TenderRequired string; TractiveEffortVsCutoff …; TractiveEffortLinearVsSpeed …; CutoffSteamUsageScaler f32; SpeedSteamUsageScaler f32; TotalSteamUsageScaler f32; BasicSteamUsage f32; Firebox …; Boiler …; Cylinders …; Blower …; Regulator …; Generator …; CompressorEjector …; SteamHeating … |
| `EngineSimulation::cTrainAirBrakeBlueprint` | BrakeType … |
| `EngineSimulation::cTrainAirBrakeDataBlueprint` | EquipmentType string; MaxForcePercentOfVehicleWeight f32; Control …; Handbrake …; GraduatedRelease string; ProportionalBrake string; MaxReleaseRate f32; MaxApplicationRate f32; MaxCylinderPressure f32; PressureForMaxForce f32; MaxSystemPressure f32; MinSystemPressure f32; Distributor …; EmergencyBraking …; AuxiliaryBraking …; PressureUsedFromPipePerPoundGained f32; PressureGainedFromOnePipePounds f32; RetainerType string; TripleValve string; TripleValveRatio f32; RetainerSlowReleaseRate f32 |
| `EngineSimulation::cTrainDualBrakeBlueprint` | VacuumBrake …; AirBrake … |
| `EngineSimulation::cTrainEPBrakeDataBlueprint` | EquipmentType string; MaxForcePercentOfVehicleWeight f32; Control …; Handbrake …; GraduatedRelease string; ProportionalBrake string; MaxReleaseRate f32; MaxApplicationRate f32; MaxCylinderPressure f32; PressureForMaxForce f32; MaxSystemPressure f32; MinSystemPressure f32; Distributor …; EmergencyBraking …; AuxiliaryBraking …; PressureUsedFromPipePerPoundGained f32; PressureGainedFromOnePipePounds f32; RetainerType string; TripleValve string; TripleValveRatio f32; RetainerSlowReleaseRate f32 |
| `EngineSimulation::cTrainVacuumBrakeBlueprint` | BrakeType … |
| `EngineSimulation::cTrainVacuumBrakeDataBlueprint` | EquipmentType string; MaxForcePercentOfVehicleWeight f32; Control …; Handbrake …; MaxReleaseRate f32; MaxApplicationRate f32; MaxCylinderPressure f32; PressureForMaxForce f32; MaxSystemPressure f32; MinSystemPressure f32; ProportionalBrake string; PressureUsedFromPipePerPoundGained f32 |
| `Localisation::cUserLocalisedString` | English string; French string; Italian string; German string; Spanish string; Dutch string; Polish string; Russian string; Other …; Key string; Arabic string; Basque string; Bulgarian string; Catalan string; Croatian string; Czech string; Danish string; Finnish string; FrenchCA string; Greek string; Hungarian string; Indonesian string; Japanese string; Korean string; Norwegian string; Portuguese string; PortugueseBR string; Romanian string; Serbian string; SimpChinese string; Slovak string; Slovenian string; Swedish string; Thai string; TradChinese string; Turkish string |
| `Localisation::cUserLocalisedString::cOtherStringLangPair` | Language string; String string |
| `Network::c3WayPattern` | RenderDescriptor …; Manual bool; REntity …; State string; TransitionTime …; FromState string |
| `Network::c3WayPattern::cSave` | Pos f32[4]; State string; FromState string |
| `Network::cDirection` | _dir string |
| `Network::cDoubleSlipPattern::cSave` | Pos f32[4]; State string; FromState string |
| `Network::cFixedNetworkComponent` | FixedNetworkPattern ref |
| `Network::cGantryComponent` | GUID … |
| `Network::cJunctionSave` | Node … |
| `Network::cLevelCrossingRoadProperty` | _offset f32; PointDirectionType string; EntityID …; Direction …; ScenarioOwned bool |
| `Network::cLoftNetwork` | NetworkID … |
| `Network::cLoftNode` | Connection …; FixedPatternRef …; RouteVector … |
| `Network::cLoftRibbon` | _length f32; RibbonID …; Height …; RouteVector …; RBottomLeft f32[2]/…; RExtents f32[2]/…; FixedPatternRef …; LockCounterWhenModified u32; Curves …; _pattern_id …; _parent_id …; Properties … |
| `Network::cMilepostComponent` | Distance f32 |
| `Network::cMilepostProperty` | ScenarioOwned bool; Entity …; _offset f32; PointDirectionType string |
| `Network::cNetworkNode::sFixedPatternRef` | FixedPattern …; FixedPatternNodeIndex i32 |
| `Network::cNetworkNode::sRConnection` | _id …; _end … |
| `Network::cNetworkRibbon::cCurveContainer::cID` | RibbonID …; NetworkTypeID … |
| `Network::cNetworkRibbon::sFixedPatternRef` | FixedPattern …; FixedPatternRibbonIndex i32 |
| `Network::cNetworkRibbonStreamed::cCurveContainerStreamed` | RibbonID …; Curve … |
| `Network::cNetworkRibbonUnstreamed::cCurveContainerUnstreamed` | RibbonID …; Curve … |
| `Network::cPlatformDescriptorProperty` | _start f32; _end f32; ScenarioOwned bool; PopulationDensity …; EdgeContainer … |
| `Network::cPlatformDescriptorProperty::sPopulationDensity` | TimebandStart …; DensityPercentage f32 |
| `Network::cPlatformGateProperty` | ScenarioOwned bool; Entity …; _offset f32; PointDirectionType string |
| `Network::cPropertyContainer` | Property …; SimpleValuePropertyEditFlag u32 |
| `Network::cRibbonContainerStreamed` | Ribbon …; Node …; Connection …; NetworkID … |
| `Network::cRibbonContainerStreamed::sConnection` | Ribbon0 …; End0 …; Ribbon1 …; End1 … |
| `Network::cRibbonContainerUnstreamed` | Ribbon …; Node … |
| `Network::cRoadNetwork` | NetworkID … |
| `Network::cRoadNode` | Connection …; FixedPatternRef …; RouteVector … |
| `Network::cRoadRibbon` | _length f32; RibbonID …; Height …; RouteVector …; RBottomLeft f32[2]/…; RExtents f32[2]/…; FixedPatternRef …; LockCounterWhenModified u32; Curves …; _pattern_id …; _parent_id …; Properties … |
| `Network::cRoadRibbonContainer` | Ribbon …; Node …; Connection …; NetworkID … |
| `Network::cRoadTPattern` | REntity …; Entity … |
| `Network::cRoadXPattern` | REntity … |
| `Network::cSectionGenericProperties` | _start f32; _end f32; BlueprintID …; SecondaryBlueprintID …; ElectrificationBlueprintID …; LoftScaleFactor f32; ScenarioOwned bool; PropertyType string; LocationType string |
| `Network::cSignalComponent` | ClientData string; Area string; Number string; AspectLimitingSpeed u32; CurrentControlMode string; LinkData …; Save … |
| `Network::cSignalComponent::cSignalSave` | Area string; Number string; CurrentControlMode string |
| `Network::cSignalProperty` | ScenarioOwned bool; Entity …; _offset f32; PointDirectionType string; _direction …; Index i32 |
| `Network::cSingleSlipPattern::cSave` | Pos f32[4]; State string; FromState string |
| `Network::cSpawnPointComponent` | FriendlyStartName string; SpawnPointOffset string; AllowOverheadWireConsists string; Allow3rdRailConsists string; Allow4thRailConsists string; MaximumConsistLength f32; Destination …; ConsistSpawnChance … |
| `Network::cSpawnPointDestination` | EntityTargetName string; FriendlyName string; AlwaysGoVia bool |
| `Network::cSpawnPointProperty` | ScenarioOwned bool; Entity …; _offset f32; PointDirectionType string; _direction … |
| `Network::cSpawnPointRandomConsistChance` | ConsistType string; ChanceOfSpawn f32 |
| `Network::cSpeedLimitSignProperty` | ScenarioOwned bool; Entity …; _offset f32; PointDirectionType string |
| `Network::cStoppingPointComponent` | UniqueName string; LocalisedName … |
| `Network::cStoppingPointProperty` | ScenarioOwned bool; Entity …; _offset f32; PointDirectionType string; Direction … |
| `Network::cTrackFollower` | Height f32; _type string; Position f32; Direction …; RibbonID … |
| `Network::cTrackMarkerComponent` | LocalisedDisplayName …; DisplayName string; Distance i32; WaitTime i32; FacingDirection string; ElectricTypeFlags u32; ConsistTypeFlags u32; IsScenarioMarker bool |
| `Network::cTrackMarkerProperty` | ScenarioOwned bool; Entity …; _start f32; _end f32; First bool |
| `Network::cTrackNetwork` | NetworkID …; RibbonContainer …; AreaMarkers … |
| `Network::cTrackNetworkElectrification` | _start f32; _end f32; ScenarioOwned bool; Property … |
| `Network::cTrackNetworkLineDirection` | _start f32; _end f32; ScenarioOwned bool; Property …; PropertyType string; LocationType string |
| `Network::cTrackNetworkLineType` | _start f32; _end f32; Property …; ScenarioOwned bool; PropertyType string; LocationType string |
| `Network::cTrackNetworkRideQuality` | _start f32; _end f32; ScenarioOwned bool; Property … |
| `Network::cTrackNetworkSpecialCollision` | _start f32; _end f32; Property …; ScenarioOwned bool |
| `Network::cTrackNetworkSpeedLimit` | _start f32; _end f32; Property …; ScenarioOwned bool; PropertyType string; LocationType string |
| `Network::cTrackNetworkTrackBedRumble` | _start f32; _end f32; ScenarioOwned bool; Property … |
| `Network::cTrackNetworkTrackRule` | _start f32; _end f32; Property …; ScenarioOwned bool; PropertyType string; LocationType string |
| `Network::cTrackNode` | Connection …; FixedPatternRef …; RouteVector …; PatternRef … |
| `Network::cTrackNode::sPatternRef` | Pattern …; PatternNodeIndex i32 |
| `Network::cTrackRibbon` | _length f32; RibbonID …; Height …; RouteVector …; RBottomLeft f32[2]; RExtents f32[2]; FixedPatternRef …; LockCounterWhenModified u32; Properties …; ExplicitDirection …; Superelevated bool |
| `Network::cTransferPointComponent` | LocalisedDisplayName …; DisplayName string |
| `Network::cTransferPointProperty` | ScenarioOwned bool; Entity …; _offset f32; PointDirectionType string |
| `Network::cTraverserSave` | Pos f32[4]; Position f32; Width f32; StepSize f32; Velocity f32; TargetIndex i32; ConsistLoaded bool; Moving bool; Flipped bool |
| `Network::cTurnoutPattern` | RenderDescriptor …; Manual bool; REntity …; State string; TransitionTime … |
| `Network::cTurnoutPattern::cSave` | Pos f32[4]; TurnoutState string |
| `Network::cTurntableSave` | Pos f32[4]; Rotation f32; AngularVelocity f32; TargetIndex i32; ConsistLoaded bool; Moving bool; Flipped bool |
| `Network::iLoftNetwork::cPatternID` | PatternID u32 |
| `Network::iRibbon::cHeight` | _position f32; _height f32; _manual bool |
| `Network::iRoadNetwork::cPatternID` | PatternID u32 |
| `Network::iTrackNetworkElectrification::cPropertyValue` | Electrification string |
| `Network::iTrackNetworkLineDirection::cPropertyValue` | LineDirection string |
| `Network::iTrackNetworkLineType::cPropertyValue` | LineType string |
| `Network::iTrackNetworkRideQuality::cPropertyValue` | LineUnevenness f32 |
| `Network::iTrackNetworkSpecialCollision::cPropertyValue` | SpecialCollision string |
| `Network::iTrackNetworkSpeedLimit::cPropertyValue` | Primary i32; Secondary i32 |
| `Network::iTrackNetworkSuperelevation::cPropertyValue` | MaxCantAngleDegrees f32; CurveToAnglePercent f32 |
| `Network::iTrackNetworkTrackBedRumble::cPropertyValue` | TrackBedRumble … |
| `Network::iTrackNetworkTrackRule::cPropertyValue` | TrackRule … |
| `cAchievement` | APIName string; Stat string; MinValue i32; Interval i32 |
| `cAchievements` | DLC i32; Achievement … |
| `cAnalogClockUpdate` | DetailLevel i32; Global bool |
| `cAnalogClockUpdateBlueprint` | PrimaryNamedTextureSet …; SecondaryNamedTextureSet …; GeometryID string; CollisionGeometryID string; Pickable string; CastsShadows string; ShadowType string; ViewType string; Palettised string; Palette0Index i32; Palette1Index i32; Palette2Index i32; HeatHaze …; TexText …; ProjectedLightElement …; Instancable bool; DetailLevelGenerationRange …; AnimSet … |
| `cAnimObjectRender` | DetailLevel i32; Global bool; Saved bool; Palette0Index u8; Palette1Index u8; Palette2Index u8 |
| `cAnimObjectRenderBlueprint` | PrimaryNamedTextureSet …; SecondaryNamedTextureSet …; GeometryID string; CollisionGeometryID string; Pickable string; CastsShadows string; ShadowType string; ViewType string; Palettised string; Palette0Index i32; Palette1Index i32; Palette2Index i32; HeatHaze …; TexText …; ProjectedLightElement …; Instancable bool; DetailLevelGenerationRange …; AnimSet …; ProjectedLight … |
| `cAnimSceneryRender` | DetailLevel i32; Global bool; Saved bool; Palette0Index u8; Palette1Index u8; Palette2Index u8 |
| `cAnimSceneryRenderBlueprint` | PrimaryNamedTextureSet …; SecondaryNamedTextureSet …; GeometryID string; CollisionGeometryID string; Pickable string; CastsShadows string; ShadowType string; ViewType string; Palettised string; Palette0Index i32; Palette1Index i32; Palette2Index i32; HeatHaze …; TexText …; ProjectedLightElement …; Instancable bool; DetailLevelGenerationRange …; AnimSet …; ProjectedLight … |
| `cAnimSceneryRenderBlueprint::cAutoAnimation` | AnimationID string; AnimationName string; AnimateInEditor string; Probability f32 |
| `cAssetBlockComponent` | Width f32; Length f32; Seed i32; Density f32; AssetBP …; ThiningLods bool; RandomRotations bool; ScaleVariance f32; CastShadows bool; AssetBP2 …; Distribution string; Ratio f32; Offset … |
| `cAssetBlockComponentBlueprint` | Width f32; Height f32; Density f32 |
| `cBlueprintLoader` | Blueprint … |
| `cBogeyBlueprint::tag_sAxle` | Radius f32; HorizontalOffset f32; NodeId string; AnimationId string |
| `cBogeyBlueprint::tag_sPivotOffset` | HorizontalOffset f32; VerticalOffset f32 |
| `cBoxBlueprint` | PrimaryNamedTextureSet …; SecondaryNamedTextureSet …; GeometryID string; CollisionGeometryID string; Pickable string; ShadowType string; ViewType string; HeatHaze …; TexText …; ProjectedLightElement …; Instancable bool; DetailLevelGenerationRange … |
| `cBrowseFiltering` | Africa string; Asia string; Australia string; Europe string; NorthAmerica string; SouthAmerica string; Modern string; Historic string; Heritage string; Mountains string; Plains string; Countryside string; Urban string; CustomTag …; CountryCode … |
| `cBulkCargoDef` | Name string; TriggerBox …; Capacity f32; BulkFreightType string; AnimationId string |
| `cCSVContainer` | CsvFile string |
| `cCabCameraPosition` | CameraOffset …; CameraDirection …; VerticalDirectionalFreedom f32; HorizontalDirectionalFreedom f32; TransitionIn string; TransitionOut string; MinFOV f32; MaxFOV f32 |
| `cCabCameraUpdate` | Flags u32; Rotation f32; Elevation f32; Fov f32; Mode i32; TargetName string; TransitionTime f32; OriginalFOV f32; ZoomTransitionTime f32; Flip180 bool; CarriageCamera bool; TimelineIndex u32 |
| `cCabCameraUpdateBlueprint` | cameraOffset …; cameraDirection …; HasWindowCamera string; windowCameraOffset …; windowCameraDirection …; verticalDirectionalFreedom f32; horizontalDirectionalFreedom f32; MinFOV f32; MaxFOV f32; WindowMinFOV f32; WindowMaxFOV f32; SpringXCoefficient f32; SpringYCoefficient f32; SpringZCoefficient f32; DampingXCoefficient f32; DampingYCoefficient f32; DampingZCoefficient f32; TimelineEntry …; camType u32 |
| `cCameraManager` | CurrentCamera …; CameraIndex u32; CabIndex u32; CameraName string; PrevCamIndex u32; CameraTimer f32 |
| `cCareerRules` | Parent …; StartScore i32; Version i32; CodeVersion i32; DLC i32; StatsGroup i32; SpeedCheckIntervalSec f32; PointsPerMPHPerInterval f32; SpeedMultiplierThresholdSec f32; SpeedMultiplier f32; ComfortCheckIntervalSec f32; PointsPerGPerInterval f32; ComfortForceLimitG f32; ComfortForceMaxScaleG f32; LateralComfortForceLimitG f32; LateralComfortForceMaxScaleG f32; LatePointsPerSecond f32; LateMuliplierPerMinute f32; EarlyPointsAddedPerSecond f32; EarlyMultiplierPerMinute f32; MissedStopPoints f32; LeaveEarlyPoints f32; ArrivalPoints f32; WheelslipPointsPerSec f32; PointsPerOpError f32; FuelUsageThreshold f32; FuelPointsPerUnitUsed f32; EmergencyBrakingPointsPerSec f32; AccuracyBonus f32; AccuracyPenalty f32; MaxAccuracyPenalty f32; CarriagesPenalty f32; MD5 string; GoldMedalThreshold u32; SilverMedalThreshold u32; BronzeMedalThreshold u32; WhistleSignPoints f32 |
| `cCargo::cCargoSave` | Level f32; IsTransferring bool; AnimRenderTime f32; Index u32 |
| `cCargoComponent` | IsPreLoaded string; InitialLevel … |
| `cCargoComponent::cCargoComponentSave` | Cargo …; IsTransferring bool; LoadAction string |
| `cCargoComponentBlueprint` | CargoDef …; CargoBlueprintID … |
| `cCinematicCameraUpdate` | Flags u32; Rotation f32; Elevation f32; Fov f32; Mode i32; TargetName string; CameraLocn …; LocnIndex i32; Time f32 |
| `cCinematicCameraUpdate::sCameraLocn` | Fov f32; SecsOffset i32; PosOri … |
| `cCloudDescription` | WispyLayerAlpha f32; ThickCloudLayerAlpha f32; StormLayerAlpha f32; ColourDarkeningIntensity f32 |
| `cCollisionComponentBlueprint` | Boxes …; RequiredAtEndOfTrack bool |
| `cCollisionVolumeComponent` | DetailLevel i32; Global bool; Saved bool; Palette0Index u8; Palette1Index u8; Palette2Index u8; Width f32; Height f32; Length f32 |
| `cCollisionVolumeComponentBlueprint` | PrimaryNamedTextureSet …; SecondaryNamedTextureSet …; GeometryID string; CollisionGeometryID string; Pickable string; CastsShadows string; ShadowType string; ViewType string; Palletised string; Pallete0Index i32; Pallete1Index i32; Pallete2Index i32; HeatHaze …; TexText …; ProjectedLightElement …; Instancable bool; DetailLevelGenerationRange …; MinimumWidth f32; MinimumHeight f32; MinimumLength f32; Width f32; Height f32; Length f32; MaximumWidth f32; MaximumHeight f32; MaximumLength f32 |
| `cConsist` | RailVehicles …; FrontFollower …; RearFollower …; Driver …; InPortalName string; DriverEngineIndex i32; PlatformRibbonGUID …; PlatformTimeRemaining f32; MaxPermissibleSpeed f32; CurrentDirection …; IgnorePhysicsFrames i32; IgnoreProximity bool |
| `cConsistEntry` | BlueprintName …; Flipped string |
| `cConsistOperations` | ActivationLevel i16; TriggeredText …; UntriggeredText …; DisplayText …; TriggerTrainStop bool; TriggerWheelSlip bool; TriggerSound …; TriggerAnimation …; SecondsDelay i16; Active bool; ArriveTime …; DepartTime …; Condition string; SuccessEvent string; FailureEvent string; Started bool; Satisfied bool; DeltaTarget …; OperationOrder bool; FirstUpdateDone bool; LastCompletedTargetIndex i32; CurrentTargetIndex u32; TargetCompletedTime f32; SuccessTextToBeSavedMessage bool; FailureTextToBeSavedMessage bool; DisplayTextToBeSavedMessage bool; WheelSlipDuration i16 |
| `cConsistValidRoute` | RouteGUID string |
| `cContainerCargoDef` | MassInKg f32; Position … |
| `cControlContainer` | Time f32; FrameTime f32; CabEndWithKey string |
| `cControlContainer::cCabInterior` | CameraTimelineIndex i32; CameraRotation f32; CameraElevation f32; HasCameraData bool |
| `cControlContainer::cChildControl` | CurrentValue f32; CurrentRatio f32; Index i32; Animating bool; Target f32; Active bool; Locked bool; ExteriorAnimationRunning bool |
| `cControlContainerBlueprint` | InteriorInterface …; CarriageInteriorInterface …; HUDControlsPath string; MinimalHUDControlsPath string; HUDControlsTexturePath string; ControlValues …; WiperPairs … |
| `cControlContainerBlueprint::cControlValue` | ControlName string; DefaultValue f32; MinimumValue f32; MaximumValue f32; BriefDescription string; DetailedDescription string; ApplyToConsist string; HUDControlID u32; InterfaceElements …; LocalisedControlName … |
| `cControlContainerBlueprint::cExteriorAnimation` | ElementName string; DifficultyType string; AnimationID string; AnimStyle string |
| `cControlContainerBlueprint::cInteriorDuoSwitch` | ElementName string; DifficultyType string; PickTransformName string; MovementType string; AnalogInputSensitivity f32; DigitalInputSensitivity f32; AnimationName string |
| `cControlContainerBlueprint::cInteriorGeometryOutput` | ElementName string; DifficultyType string; AnimationName string; OutputInterface string |
| `cControlContainerBlueprint::cInteriorGeometrySlaveOutput` | ElementName string; DifficultyType string; AnimationName string; OutputInterface string |
| `cControlContainerBlueprint::cInteriorInterface` | InteriorGeometryID string; NumberOfCabs string; InteriorCamera …; CabOcclusion … |
| `cControlContainerBlueprint::cInteriorIrregularNotchedLever` | ElementName string; DifficultyType string; PickTransformName string; MovementType string; AnalogInputSensitivity f32; DigitalInputSensitivity f32; AnimationName string; OutputInterface string; RestInNotchedPosition string; DisplayNotchName string; Notch … |
| `cControlContainerBlueprint::cInteriorIrregularNotchedLever::cExtendedNotchData` | Identifier string; Value f32; LocalisedNotchName …; Colour … |
| `cControlContainerBlueprint::cInteriorIrregularNotchedLever::cNotchData` | Identifier string; Value f32 |
| `cControlContainerBlueprint::cInteriorLever` | ElementName string; DifficultyType string; PickTransformName string; MovementType string; AnalogInputSensitivity f32; DigitalInputSensitivity f32; AnimationName string; OutputInterface string |
| `cControlContainerBlueprint::cInteriorMultiRefLever` | ElementName string; DifficultyType string; PickTransformName string; MovementType string; AnalogInputSensitivity f32; DigitalInputSensitivity f32; AnimationName string; OutputInterface string; ControlReference … |
| `cControlContainerBlueprint::cInteriorMultiRefLever::cControlReference` | ReferenceName string; MinimumValue f32; MaximumValue f32; OutputAtMin f32; OutputAtMax f32; DisableInput bool |
| `cControlContainerBlueprint::cInteriorNotchedLever` | ElementName string; DifficultyType string; PickTransformName string; MovementType string; AnalogInputSensitivity f32; DigitalInputSensitivity f32; AnimationName string; OutputInterface string; RestInNotchedPosition string; NumberOfNotches f32 |
| `cControlContainerBlueprint::cInteriorPushButton` | ElementName string; DifficultyType string; PickTransformName string; MovementType string; AnalogInputSensitivity f32; DigitalInputSensitivity f32; AnimationName string; OutputInterface string; AutoRelease string |
| `cControlContainerBlueprint::cInteriorVisibilityObject` | ElementName string; DifficultyType string; LowerVisibilityThreshold f32; UpperVisibilityThreshold f32; TransformName string; ThresholdType string; OutputInterface string |
| `cControlContainerBlueprint::cWiperPair` | SlaveToAnimationA string; SlaveToAnimationB string; TextureID string; NormalsTextureID string |
| `cCouplingCameraUpdateBlueprint` | camType u32; DistanceSide f32; NearDistanceTop f32; FarDistanceTop f32 |
| `cCouplingConnectionBlueprint` | Type string; CoupledGeometry string; ReceivingGeometry string; PivotType string; MinDistance f32; MaxDistance f32; TargetDistance f32; SpringCoefficient f32; Damping f32; MaxForce f32; ManualCoupling bool |
| `cCurveArc` | Curvature f32; Length f32; StartPos …; StartTangent f32[2]/…; CurveSign f32 |
| `cCurveCatenary` | Length f32; StartPos …; StartTangent f32[2]; CurveType string; CurveScale f32; StartOffsetA f32[4]; StartOffsetB f32[4]; EndOffsetA f32[4]; EndOffsetB f32[4] |
| `cCurveEasement` | Length f32; StartPos …; StartTangent f32[2]/…; Sharpness f32; Offset f32; OffsetIsZero bool; L0 f32; CurveSign f32; TraversalSign f32; L0Offset f32[4]/…; L0Tangent f32[2]/… |
| `cCurveStraight` | Length f32; StartPos …; StartTangent f32[2]/… |
| `cDecalComponent` | Width f32; Length f32 |
| `cDecalComponentBlueprint` | Pickable string; Width f32; Length f32; TextureID string |
| `cDigitalClockUpdate` | DetailLevel i32; Global bool; Saved bool; Palette0Index u8; Palette1Index u8; Palette2Index u8 |
| `cDigitalClockUpdateBlueprint` | PrimaryNamedTextureSet …; SecondaryNamedTextureSet …; GeometryID string; CollisionGeometryID string; Pickable string; CastsShadows string; ShadowType string; ViewType string; Palettised string; Palette0Index i32; Palette1Index i32; Palette2Index i32; HeatHaze …; TexText …; ProjectedLightElement …; Instancable bool; DetailLevelGenerationRange …; AnimSet … |
| `cDriver` | FinalDestination …; PlayerDriver bool; ServiceName …; InitialRV …; StartTime f32; StartSpeed f32; EndSpeed f32; ServiceClass i32; ExpectedPerformance f32; PlayerControlled bool; PriorPathingStatus string; PathingStatus string; RepathIn f32; ForcedRepath bool; OffPath bool; StartTriggerDistanceFromPlayerSquared f32; DriverInstructionContainer …; UnloadedAtStart bool |
| `cDriverInstructionContainer` | DriverInstruction … |
| `cDriverInstructionTarget` | DisplayName string; Timetabled bool; Performance i32; MinSpeed i32; DurationSecs f32; EntityName string; TrainOrder bool; Operation string; Deadline …; PickingUp bool; Duration u32; HandleOffPath bool; EarliestDepartureTime f32; DurationSet bool; ReversingAllowed bool; Waypoint bool; ProgressCode string; ArrivalTime f32; DepartureTime f32; TickedTime f32; DueTime f32; RailVehicleNumber …; TimingTestTime f32; GroupName …; ShowRVNumbersWithGroup bool; ScenarioChainTarget bool; ScenarioChainGUID …; Hidden bool |
| `cDynamicEntity` | Component …; BlueprintID …; Name string; ReskinBlueprintID …; EntityID … |
| `cEditCameraUpdateBlueprint` | camType u32; MinSpeed f32; MaxSpeed f32; MinSpeedAltitude f32; MaxSpeedAltitude f32 |
| `cEditorSceneryRender` | DetailLevel i32; Global bool; Saved bool; Palette0Index u8; Palette1Index u8; Palette2Index u8 |
| `cEditorSceneryRenderBlueprint` | PrimaryNamedTextureSet …; SecondaryNamedTextureSet …; GeometryID string; CollisionGeometryID string; Pickable string; CastsShadows string; ShadowType string; ViewType string; Palettised string; Palette0Index i32; Palette1Index i32; Palette2Index i32; HeatHaze …; TexText …; ProjectedLightElement …; Instancable bool; DetailLevelGenerationRange … |
| `cEditorSoundAreaRender` | DetailLevel i32; Global bool; Saved bool; Palette0Index u8; Palette1Index u8; Palette2Index u8 |
| `cEmitterComponentBlueprint` | _iMaxParticles i32; _sEmitterProperties …; _sParticleProperties …; _bRandomizeTexture string; _texID string; _iRowColumnSize i32; _fFrameSwitchTime f32; ShaderName string; BoundingRadius f32 |
| `cEngine` | PantographInfo string; PantographIsDirectional bool; LastPantographControlValue f32; Flipped bool; UniqueNumber string; GUID string; Followers …; TotalMass f32; Speed f32; Velocity …; InTunnel bool; DisabledEngine bool; AWSTimer f32; AWSExpired bool; TPWSDistance f32 |
| `cEngineComponentBlueprint` | NumberingList …; NumberingFormat string; Numberings u32; FrontCouplingBlueprintID …; RearCouplingBlueprintID …; FrontCouplingPivot …; RearCouplingPivot …; FrontCouplingReceivingPoint …; RearCouplingReceivingPoint …; Mass f32; EaseOfDerailment f32; FrontPivotX f32; FrontPivotY f32; BackPivotX f32; BackPivotY f32; CollisionCentreX f32; CollisionCentreY f32; CollisionWidth f32; CollisionHeight f32; CollisionLength f32; DragCoefficient f32; RollingFrictionCoefficient f32; DryFriction f32; WetFriction f32; SnowFriction f32; SandFrictionMultiplier f32; Bogey …; StopgoRemapper string; IntermediateRemapper string; ExpertRemapper string; BogieAudioControlName string; CouplingAudioControlName string; AnimatedBodyNodeName string; ShowOnTrackProfile string; ValidStandaloneLoco string; EngineType string; EngineName string; LocalisedEngineName …; DriverPosition …; DriverPresent string; HeadOutCameraBlueprint …; ScriptDrivenParticles string; MaxPermissibleSpeed f32; ShowDerailment string |
| `cEngineSimAirBrake` | CylinderPressure f32; BrakeForce f32; HandBrakeSetting f32; TargetCylinderPressure f32; EmergencyResPressure f32; TrainVacuumPipePressure f32; TrainAirPipePressure f32; TripleValveBias string; MainResAirPipePressure f32; MainResVacuumPipePressure f32; MaxUsablePressure f32; BrakeFade f32; BrakeLock f32; Activated bool; HandBrakeActivatedByEngine bool; RetainingBrakeState string; AuxResPressure f32; MaxAuxResPressure f32; EmergencyResChargeRate f32; EmergencyBrakeTriggerRate f32; MaxAuxiliaryChargingRate f32 |
| `cEngineSimComponent` | ControlType string |
| `cEngineSimComponentBlueprint` | SubSystem … |
| `cEngineSimContainerBlueprint` | EngineSimFile … |
| `cEngineSimSubComponentBlueprint` | CSVReference …; ScriptValueInitialiser …; Identifier string |
| `cEntityContainer` | StaticChildrenMatrix … |
| `cEntityContainerBlueprint` | TrackTerrainInEditor bool; Children … |
| `cEntityContainerBlueprint::sChild` | ChildName string; BlueprintID …; Matrix …; ParentNodeName string |
| `cExternalCameraUpdateBlueprint` | FollowTargetMovement string; MinTargetDistance f32; MaxTargetDistance f32 |
| `cFarCoordinate` | RouteCoordinate …; TileCoordinate … |
| `cFarMatrix` | Height f32; RXAxis f32[4]/…; RYAxis f32[4]/…; RZAxis f32[4]/…; RFarPosition … |
| `cFarVector2` | X …; Z … |
| `cGUID` | UUID …; DevString string |
| `cGantryComponentBlueprint` | PushOff string; Node … |
| `cGantryComponentBlueprint::sNodeDescriptor` | AnchorType string; ChildName string; NodeName string; LoftBlueprintID … |
| `cHcColour` | Red f32; Green f32; Blue f32; Alpha f32 |
| `cHcR3dBox` | Width f32; Height f32; Depth f32; Element … |
| `cHcRMatrix4x4` | Element … |
| `cHcRVector2` | Element … |
| `cHcRVector4` | Element … |
| `cHeadLightFlareComponentBlueprint` | FlareTextureID string; FlareSizeX f32; FlareSizeY f32; FlareStartSizeX f32; FlareStartSizeY f32; LensFlareTextureID string; NumFlareTextures i32; FadeStartDistance f32; FadeEndDistance f32; LensFlareIntensity f32; ExtrusionOffset f32; LensFlare … |
| `cHeadLightFlareComponentBlueprint::sLensFlare` | ImageIndex i32; LensScaleX f32; LensScaleY f32; LensOffset f32 |
| `cHeadOutCameraUpdateBlueprint` | PrimarySide string; CameraLeftOffset …; CameraRightOffset …; camType u32 |
| `cHeightFieldTile` | X i32; Y i32; (blob) |
| `cLineDescriptor` | Width f32; Colour … |
| `cMetadataBlueprint::cBlueprintGroupMetaDataEntry` | Name string; BrowseFiltering …; ThumbnailTexture …; GroupDisplayName …; BlueprintID … |
| `cMetadataBlueprint::cMetaDataThumbnailTexture` | ThumbnailTextureID string; CoordsLeft i32; CoordsTop i32; CoordsWidth i32; CoordsHeight i32 |
| `cMetadataBlueprint::cRouteMetaDataEntry` | Name string; BrowseFiltering …; ThumbnailTexture …; RouteGUID string |
| `cMixMap` | TileX i32; TileY i32; RLeft i32; RTop i32; RRight i32; RBottom i32; (blob) |
| `cMixTexDescriptor` | BaseTextureName string; BaseSpringTextureName string; BaseSummerTextureName string; BaseAutumnTextureName string; BaseWinterTextureName string; DisplayName string; LocalisedDisplayName …; Wang string; FloraIndex u32; FloraDensity f32; Category string |
| `cNamedTextureSetBlueprint::sTextureEntry` | TextureName string; TextureID string |
| `cNetworkPropertyResourceManagerBlueprint::sTrackSpeedLimitTexture` | TextureID string; Speed i32 |
| `cNormFloat` | Position f32 |
| `cOcclusionVolumeComponent` | FadeWidthPercent f32; FadeHeightPercent f32; FadeLengthPercent f32; Colour …; Saved bool |
| `cOcclusionVolumeComponentBlueprint` | BlocksPrecipitation string; LightOcclusionEnabled string; Colour …; FadeWidthPercent f32; FadeHeightPercent f32; FadeLengthPercent f32; IgnoreForwardShaded string |
| `cOwnedEntity` | Component …; BlueprintID …; ReskinBlueprintID …; Name string; EntityID … |
| `cPassengerDoorwayDef` | Name string; DoorSide string; OffsetX f32; OffsetZ f32; RatePerSecond f32 |
| `cPickUpFuelOrFreight` | ActivationLevel i16; TriggeredText …; UntriggeredText …; DisplayText …; TriggerTrainStop bool; TriggerWheelSlip bool; TriggerSound …; TriggerAnimation …; SecondsDelay i16; Active bool; ArriveTime …; DepartTime …; Condition string; SuccessEvent string; FailureEvent string; Started bool; Satisfied bool; DeltaTarget …; RailVehicleLoaded … |
| `cPickUpPassengers` | ActivationLevel i16; SuccessTextToBeSavedMessage bool; FailureTextToBeSavedMessage bool; DisplayTextToBeSavedMessage bool; TriggeredText …; UntriggeredText …; DisplayText …; TriggerTrainStop bool; TriggerWheelSlip bool; WheelSlipDuration i16; TriggerSound …; TriggerAnimation …; SecondsDelay i16; Active bool; ArriveTime …; DepartTime …; Condition string; SuccessEvent string; FailureEvent string; Started bool; Satisfied bool; DeltaTarget …; TravelForwards bool; UnloadPassengers bool |
| `cPlatformCharactersBlueprint::sPlatformCharacter` | PlatformCharacter …; PercentageUsage f32; WalkGroundSpeed f32; ShuffleGroundSpeed f32; UseInSpring string; UseInSummer string; UseInAutumn string; UseInWinter string; UseInDry string; UseInRain string |
| `cPlatformCharactersBlueprint::sPopulationDensity` | TimebandStart …; DensityPercentage f32 |
| `cPlatformCharactersBlueprint::sTimeHoursMinutes` | Hours i32; Minutes i32 |
| `cPlatformGateComponentBlueprint` | GateDirection string |
| `cPointLightComponent` | Radius f32; Colour …; CastShadow bool; Saved bool |
| `cPointLightComponentBlueprint` | Radius f32; Colour …; CastShadow bool; DayNightCycle bool; AnimTexture string; ProjectedTexture string |
| `cPosOri` | RFarMatrix …; Scale f32[4] |
| `cPrecipitationDescription` | BottomLeftViewSpaceOffset …; TopRightViewSpaceOffset …; BottomLeftUV …; TopRightUV …; AlphaTop u32; AlphaBottom u32; ParticleStreakMultiplier f32; TextureID string |
| `cProceduralSceneryTile` | X i32; Y i32; DataSize u32; (blob) |
| `cRVector2` | X f32; Y f32 |
| `cRVector3` | X f32; Y f32; Z f32 |
| `cRailVehicleComponentBlueprint::tag_sBogey` | BogeyPivotX f32; BogeyPivotY f32; BogeyBlueprint … |
| `cRecordSet` | Record … |
| `cRouteBlueprint::sSkies` | SpringSkyBlueprint …; SummerSkyBlueprint …; AutumnSkyBlueprint …; WinterSkyBlueprint … |
| `cRouteCoordinate` | Distance i32 |
| `cRouteVector2` | X …; Z … |
| `cSLCloudLayer` | IsInfinite string; Longitude f64; Latitude f64; BaseAltitude f32; BaseWidth f32; BaseLength f32; RelativeToCameraAltitude string; Thickness f32; Density f32; Alpha f32; CloudType string; VoxelSpinRate f32; EnableGrowth bool; InitialGrowthIterations i32; PrecipitationType string; PrecipitationRate f32 |
| `cScenarioAnimRender` | DetailLevel i32; Global bool; Saved bool; Palette0Index u8; Palette1Index u8; Palette2Index u8; AnimName string; Looping bool; Speed f32; AnimTime … |
| `cScenarioAnimRenderBlueprint` | PrimaryNamedTextureSet …; SecondaryNamedTextureSet …; GeometryID string; CollisionGeometryID string; Pickable string; CastsShadows string; ShadowType string; ViewType string; Palettised string; Palette0Index i32; Palette1Index i32; Palette2Index i32; HeatHaze …; TexText …; ProjectedLightElement …; Instancable bool; DetailLevelGenerationRange …; AnimSet … |
| `cScenarioNetworkProperties` | Property …; SimpleValuePropertyReplacement … |
| `cScenarioNetworkProperties::cNetworkRibbonSimplePropertyReplacement` | ID …; SimpleValuePropertyEditFlag u32; RibbonLength f32; RibbonStartPosition …; RibbonEndPosition …; RibbonExplicitDirection …; Property … |
| `cScenarioNetworkProperties::cUnlinkedPropertyPair` | ID …; Property … |
| `cScenarioProperties` | ID …; String …; DisplayName …; Description …; Briefing …; StartLocation …; ScenarioClass string; StartTime f32; DurationMins i32; StartDD i32; StartMM i32; StartYYYY i32; Season string; WeatherBlueprint …; WeatherExtensionBlueprint …; Rating i32; LocoClass string; HasRollingStart bool; LoadedFromRollingStart bool; FrontEndDriverList …; RequiredSet …; Gizmo …; SimulationTime f32; AuthoredLanguage string; Version f32; Author string; DispatcherVersion string; RBlueprintSetPreLoad …; NamedEntity …; Condition …; DeferredEvent …; CheckedCondition …; CareerRules …; MD5 string; MessageEvent …; SimpleControlsOnly bool; ExpertControlsOnly bool; LocksScenario …; StartDestString …; TemplateStartDestMapping …; IsTemplateGenerated bool; IsQuickDrive bool; TemplateScenarioGUID …; WorkshopId u64; WorkshopBy u64; WorkshopTags string; StartInCab bool; IsClonedDLC bool; StartLongitude f64; StartLatitude f64; StartHeight f32 |
| `cScenarioProperties::cGuidToNameMapping` | Guid …; Name string |
| `cSceneryRender` | DetailLevel i32; Global bool; Saved bool; Palette0Index u8; Palette1Index u8; Palette2Index u8 |
| `cSceneryRenderBlueprint` | PrimaryNamedTextureSet …; SecondaryNamedTextureSet …; GeometryID string; CollisionGeometryID string; Pickable string; CastsShadows string; ShadowType string; ViewType string; Palettised string; Palette0Index i32; Palette1Index i32; Palette2Index i32; HeatHaze …; TexText …; ProjectedLightElement …; Instancable bool; DetailLevelGenerationRange …; ProjectedLight … |
| `cSceneryRenderBlueprint::sDetailLevelGenerationRange` | HighestLevel_1isHighest i32; LowestLevel_10isLowest i32 |
| `cSceneryRenderBlueprint::sHeatHaze` | Matrix …; Width f32; Length f32 |
| `cSceneryRenderBlueprint::sProjectedLight` | TextureID string; Matrix …; FOV f32; Type string |
| `cSceneryRenderBlueprint::sTexText` | TextureID string; TexTextID string; FontID i32; Position …; Colour … |
| `cScenerySnapComponentBlueprint` | SnapRadius f32; SnapType string; SnapZoneOffset …; DefaultColour …; HighlightColour …; SelectedAsSourceColour …; MaxDistanceFromCamera f32 |
| `cScriptComponent` | DebugDisplay bool; StateName string |
| `cScriptComponentBlueprint` | Name string |
| `cScriptValueInitialiser` | Name string; Value f32 |
| `cSectionRenderBlueprint` | CrossSectionID string; CrossSectionCapID string; CrossSectionWidth f32; CrossSectionHeight f32; CatenaryID string; StartGeometryBPID …; MiddleGeometryBPID …; EndGeometryBPID …; RotateEndGeometry string; PopulationFrequency f32; ProfileMatchesPopulation string; LeftOffset f32; RightOffset f32; CapIfSectionTypeChange string; StartBufferOffset f32; EndBufferOffset f32; EditorOnly string; SpecialCurve string |
| `cShapeViewerCameraUpdateBlueprint` | camType u32; MinSpeed f32; MaxSpeed f32; MinSpeedAltitude f32; MaxSpeedAltitude f32 |
| `cSignalComponentBlueprint` | NumberOfTrackLinks u32; Stopping string; JunctionSignalType string; ControlMode string |
| `cSignalDescriptor` | SignalRed …; SignalAmber …; SignalGreen …; SignalFailed …; SignalAutoRed …; SignalAutoYell …; SignalAutoDblYell …; SignalAutoGreen …; SignalCtrlInactive …; SignalCtrlRed …; SignalCtrlYell …; SignalCtrlDblYell …; SignalCtrlGreen …; SignalCallOnInactive …; SignalCallOnRed …; SignalCallOnYell …; SignalCallOnDblYell …; SignalCallOnGreen …; SignalCallOn … |
| `cSilverLiningWeatherType` | TypeName string; WindDirection f32; WindSpeed f32; WindMinAltitude f32; WindMaxAltitude f32; CloudLayer …; CrepuscularEffect f32 |
| `cSkyTimeInfo` | InfoSun …; InfoMoon … |
| `cSoundBlueprint::sEditorRenderData` | InnerGeometryID string; InnerVisualSoundRadius f32; OuterGeometryID string; OuterVisualSoundRadius f32 |
| `cSoundComponentBlueprint` | ProxyName string; Type string |
| `cSpawnPointComponentBlueprint` | SpawnPointType string |
| `cSpotLightComponent` | Radius f32; Phi f32; Theta f32; Colour …; CastShadow bool; Saved bool |
| `cSpotLightComponentBlueprint` | Radius f32; Phi f32; Theta f32; Colour …; CastShadow bool; DayNightCycle bool; AnimTexture string; ProjectedTexture string |
| `cSpriteDescriptor` | MaxPxSize f32; MinPxSize f32; ScaleAtMaxSize f32; ScaleAtMinSize f32; ScaleAtAlphaedIn f32; ScaleAtAlphaedOut f32; TextOffset …; TextureIDUnhighlighted string; TextureIDHighlighted string |
| `cStopAtDestinations` | ActivationLevel i16; SuccessTextToBeSavedMessage bool; FailureTextToBeSavedMessage bool; DisplayTextToBeSavedMessage bool; TriggeredText …; UntriggeredText …; DisplayText …; TriggerTrainStop bool; TriggerWheelSlip bool; WheelSlipDuration i16; TriggerSound …; TriggerAnimation …; SecondsDelay i16; Active bool; ArriveTime …; DepartTime …; Condition string; SuccessEvent string; FailureEvent string; Started bool; Satisfied bool; DeltaTarget …; TravelForwards bool |
| `cTODColour` | Time …; UpperSkyColour …; LowerSkyColour …; SkyGradientHeight f32; SunGlareColour …; SunGlareAmount f32; SunLightColour …; CloudColour …; MoonLightColour …; BackFillColour …; UplightColour …; AmbientColour …; FogColour …; FogStart f32; FogEnd f32 |
| `cTender` | PantographInfo string; PantographIsDirectional bool; LastPantographControlValue f32; Flipped bool; UniqueNumber string; GUID string; Followers …; TotalMass f32; Speed f32; Velocity …; InTunnel bool; CoalLevel f32; WaterLevel f32 |
| `cTenderComponentBlueprint` | NumberingList …; NumberingFormat string; Numberings u32; FrontCouplingBlueprintID …; RearCouplingBlueprintID …; FrontCouplingPivot …; RearCouplingPivot …; FrontCouplingReceivingPoint …; RearCouplingReceivingPoint …; Mass f32; EaseOfDerailment f32; FrontPivotX f32; FrontPivotY f32; BackPivotX f32; BackPivotY f32; CollisionCentreX f32; CollisionCentreY f32; CollisionWidth f32; CollisionHeight f32; CollisionLength f32; DragCoefficient f32; RollingFrictionCoefficient f32; DryFriction f32; WetFriction f32; SnowFriction f32; SandFrictionMultiplier f32; Bogey …; StopgoRemapper string; IntermediateRemapper string; ExpertRemapper string; BogieAudioControlName string; CouplingAudioControlName string; AnimatedBodyNodeName string; TrainBrakeAssembly … |
| `cTexturedBlockComponentBlueprint` | MinimumWidth f32; MinimumHeight f32; MinimumLength f32; Width f32; Height f32; Length f32; LeftUVBoxMap f32; TopUVBoxMap f32; FrontUVBoxMap f32; MaximumWidth f32; MaximumHeight f32; MaximumLength f32; TextureLeftName string; TextureTopName string; TextureFrontName string |
| `cTileCoordinate` | Distance f32 |
| `cTrackDescriptor` | MaxPxSize f32; MinPxSize f32; ScaleAtMaxSize f32; ScaleAtMinSize f32; Colour … |
| `cTrackGantrySetBlueprint2::cTrackGantryBlueprint2` | BlueprintID …; TrackSpan u32; TrackSpanRange f32; AnchorPoint string |
| `cTrackGantrySetBlueprint::cTrackGantryBlueprint` | Name string; LeftBlueprintID …; MiddleBlueprintID …; RightBlueprintID …; TrackSpanMin f32; TrackSpanMax f32; DistanceBetweenGantries f32 |
| `cTrackMarkerComponentBlueprint` | TrackMarkerType string |
| `cTrackMarkerSceneryRender` | DetailLevel i32; Global bool; Saved bool; Palette0Index u8; Palette1Index u8; Palette2Index u8 |
| `cTrackMarkerSceneryRenderBlueprint` | PrimaryNamedTextureSet …; SecondaryNamedTextureSet …; GeometryID string; CollisionGeometryID string; Pickable string; CastsShadows string; ShadowType string; ViewType string; HeatHaze …; TexText …; ProjectedLightElement …; Instancable bool; DetailLevelGenerationRange … |
| `cTrackSectionBlueprint::sJunctionPropertiesDesc` | CheckRailIndent f32; GuardRailLength f32; GuardRailExtLength f32; GuardRailExtOffset f32; RailWidth f32; SleeperPitch f32; SleeperHeight f32; SleeperGaugeExt f32; SleeperWidth f32; SleeperMaxLength f32; SleeperTextureID string; SleeperTextureNormalID string; SleeperMinU f32; SleeperMaxU f32; SleeperMinV f32; SleeperMaxV f32 |
| `cTrackSideCameraUpdateBlueprint` | camType u32; StepAhead f32; NearCameraOffset f32; FarCameraOffset f32; UnderCarriageCameraHeight f32; OverCarriageCameraHeight f32 |
| `cTransferPointComponentBlueprint` | CargoType string; TransferRate f32; TransferDirection string; TriggerBox …; FreightNodeMatrix …; ContainerBlueprintID …; BlueprintID …; SecondsAIToWaitForLoading u32 |
| `cTriggerInstruction` | ActivationLevel i16; SuccessTextToBeSavedMessage bool; FailureTextToBeSavedMessage bool; DisplayTextToBeSavedMessage bool; TriggeredText …; UntriggeredText …; DisplayText …; TriggerTrainStop bool; TriggerWheelSlip bool; WheelSlipDuration i16; TriggerSound …; TriggerAnimation …; SecondsDelay i16; Active bool; ArriveTime …; DepartTime …; Condition string; SuccessEvent string; FailureEvent string; Started bool; Satisfied bool; DeltaTarget …; StartTime f32 |
| `cTunnelComponent` | Width f32; Length f32 |
| `cTunnelComponentBlueprint` | Pickable string |
| `cVolume` | DetailLevel i32; Global bool; Saved bool; Palette0Index u8; Palette1Index u8; Palette2Index u8; Width f32; Height f32; Length f32 |
| `cVolumeBlueprint` | PrimaryNamedTextureSet …; SecondaryNamedTextureSet …; GeometryID string; CollisionGeometryID string; Pickable string; CastsShadows string; ShadowType string; ViewType string; Palettised string; Palette0Index i32; Palette1Index i32; Palette2Index i32; HeatHaze …; TexText …; ProjectedLightElement …; Instancable bool; DetailLevelGenerationRange …; MinimumWidth f32; MinimumHeight f32; MinimumLength f32; Width f32; Height f32; Length f32; MaximumWidth f32; MaximumHeight f32; MaximumLength f32 |
| `cWagon` | PantographInfo string; PantographIsDirectional bool; LastPantographControlValue f32; Flipped bool; UniqueNumber string; GUID string; Followers …; TotalMass f32; Speed f32; Velocity …; InTunnel bool |
| `cWagonComponentBlueprint` | NumberingList …; NumberingFormat string; Numberings u32; FrontCouplingBlueprintID …; RearCouplingBlueprintID …; FrontCouplingPivot …; RearCouplingPivot …; FrontCouplingReceivingPoint …; RearCouplingReceivingPoint …; Mass f32; EaseOfDerailment f32; FrontPivotX f32; FrontPivotY f32; BackPivotX f32; BackPivotY f32; CollisionCentreX f32; CollisionCentreY f32; CollisionWidth f32; CollisionHeight f32; CollisionLength f32; DragCoefficient f32; RollingFrictionCoefficient f32; DryFriction f32; WetFriction f32; SnowFriction f32; SandFrictionMultiplier f32; Bogey …; StopgoRemapper string; IntermediateRemapper string; ExpertRemapper string; BogieAudioControlName string; CouplingAudioControlName string; AnimatedBodyNodeName string; MaxComfortableAcceleration f32; TrainBrakeAssembly … |
| `cWaterComponent` | Width f32; Length f32; Global bool; Colour …; MurkDepth f32 |
| `cWaterComponentBlueprint` | Pickable string; Reflections string; Colour …; MurkDepth f32 |
| `cWeatherEvent` | Type string; Time f32 |
| `cWeatherType` | WindDirection f32; WindSpeed f32; PrecipitationType string; PrecipitationDensity f32; PrecipitationSpeed f32; FogOverride string; FogColour …; FogStart f32; FogEnd f32; BlendInTime f32; CloudType string; LightningDensity f32; LightningFrequency f32 |
| `cYardCameraUpdateBlueprint` | camType u32; MinAltitude f32; MaxAltitude f32 |
| `iAnimObjectRenderBlueprint::cAnimation` | AnimationID string; AnimationName string; AnimateInEditor string |
| `iBlueprintLibrary::cAbsoluteBlueprintID` | BlueprintSetID …; BlueprintID string |
| `iBlueprintLibrary::cBlueprintSetID` | Provider string; Product string |
| `iBrowseableBlueprint::cBrowseInformation` | DisplayName …; Description …; Category string; ValidInScenarios string |
| `iInputMapper::cInputMapEntry` | State i32; Device string; ButtonState string; Button string; ShiftButton string; Axis string; Name string; Parameter string; NewState i32 |
| `iRailVehicleBlueprint::cBrowseRVInformation` | DisplayName … |
| `iTrackRulesBlueprint::sCurvatureLimits` | MaxSpeedTolerance u32; MinRadius u32 |
| `iTrackRulesBlueprint::sPatternEntityDesc` | Blueprint …; SidewaysOffset f32; AnimID string; TransitionTime f32 |
| `iTrafficControllerBlueprint::cLaneProp` | fMaxSpeed f32; iPopulationDensity i32 |
| `iTrafficControllerBlueprint::cVehicleModel` | BlueprintID string |
| `sDriverFrontEndDetails` | ServiceName …; LocoName …; LocoBP …; StartLocation …; LocoClass string; LocoAuthor string; FilePath string; Longitude f64; Latitude f64; Height f32; PlayerDriver bool |
| `sEmitterBPProp` | _iParticlesToRelease i32; _iParticleEmissionRollOffRate i32; _fTimeBeforeRestart f32; _bRestartEmitting string; _vInitVelocity …; _vGravity …; _v2Spread …; _fEmissionRate f32; _fVelocityVariance f32; _fResistanceFactor f32; _bIntense string |
| `sEngineSimBrakesSerializeInfo` | TrainBrakeExists bool; LocoBrakeExists bool |
| `sEngineSimContainerSerializeInfo` | SimulationExists bool |
| `sParticleBPProp` | _bSwitchColor string; _bIsMesh string; _HcInitialColor …; _HcMidColor …; _HcFinalColor …; _fPercSwitchToMidColor f32; _fSpin f32; _fSize f32; _fFinalSize f32; _fLifeCycle f32; _fParticleTemp f32; _fParticleMass f32; _vSpinAxis … |
| `sSkyBodyInfo` | RiseTime …; SetTime …; AzimuthAngle f32 |
| `sTimeOfDay` | _iHour i32; _iMinute i32; _iSeconds i32 |
| `sVector3` | X f32; Y f32; Z f32 |
