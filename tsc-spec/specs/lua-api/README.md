# Lua API catalogue

Status: draft. Names: registration tables in GameManagerVC64.dll (T01). Args and returns:
public Dovetail SDK docs and community typings. Names by object type are confirmed by traces (S02), most arguments and returns are not.

Source column: `doc` = official SDK docs; `usage` = only typings or example calls; `inferred` = same
implementation as a documented function; `static` = read from the game code (no public source); `?` = nothing found. Sources are listed in each file.

Object functions are called as `Call("Fn")`, `Call("*:Fn")` or `Call("name:Fn")`, never as plain globals.
Scenario scripts reach the same functions with `SysCall("PlayerEngine:Fn")` or `SysCall("<object>:Fn")`.
"Script type" in the tables is inferred from the registering object; see the traced table below for what scripts are really offered.

Coverage by unique name (177): doc 111, static 52, usage 9, inferred 2, from captures or IDA 3.

## Which scripts reach which object types (traced)

Captures (read with `tq register`): `luaapi-register-20261219` (London-Peterborough, Class 166; 2,303 scripts),
`luaapi-scenario-20261219` (tutorial "Driving a Diesel Locomotive with Expert Controls") and
`luaapi-wagons-20261219` ("Coals to Newcastle"). Each table was read the first time a script called into it.
For all 13 object types and 5 managers seen, the number of functions equals the static count.

| Object type | Functions | Offered to |
|---|---|---|
| Any entity; Position/orientation; Scripted scenery object | 1; 2; 6 | every script attached to an object |
| Model nodes | 2 | most scripts; not the 16t wagon or shunt signals |
| Animated model | 5 | vehicles and signals with animated models |
| Signal | 22 | signals, and also AWS and TPWS track equipment |
| Level crossing | 3 | level crossings |
| Engine | 28 | engine, coach **and engine simulation** scripts |
| Rail vehicle | 20 | wagon scripts (the same 20 names are part of the engine's 28) |
| Cab controls | 12 | engine, coach, engine simulation **and wagon** scripts |
| Particle emitter; point light; spot light children | 8; 5; 9 | vehicles that have such parts |
| `ScenarioManager`; `AchievementManager`; `WeatherController`; `CameraManager`; `WindowsManager` | 28; 4; 4; 3; 2 | any script, through `SysCall` |

**How `SysCall("Name:Fn")` finds its target** (static analysis, agrees with the capture): managers are searched first, by
name. If none has the function, `Name` is looked up as an object of the scenario, such as
`PlayerEngine`, which then offers its own functions. Nothing checks the type of the calling script.
Without a `Name:`, every manager is searched and the first match is used.

IDA: `cSingletonManager_CallLuaFunction`, `0x1806d9ea0`.

**Types** (scenario capture): the functions documented as returning true/false return the **number** 1 or 0:
`BeginConditionCheck`, `TriggerDeferredEvent`, `JumpTo`, `LookAt`. Arguments the script wrote as 0/1 arrive as numbers.

A function that is offered is not proof that it works there: the table says only that the call will be found.

## Script-callable functions

| Name | Object type | Script type (inferred) | Access | Args | Returns | Source | IDB name |
|---|---|---|---|---|---|---|---|
| [Call](Call.md) | Global (every script) | all | `global` | target, ... | return values of Fn | doc | `cScriptState::Lua_Call` |
| [SysCall](SysCall.md) | Global (every script) | all | `global` | target, ... | return values of Fn | doc | `cScriptState::Lua_SysCall` |
| [Print](Print.md) | Global (every script) | all | `global` | text | none documented | usage | `cScriptState::Lua_Print` |
| [Is64Bit](Is64Bit.md) | Global (every script) | all | `global` | none | true | static | `cScriptState::Lua_Is64Bit` |
| [ActivateNode](ActivateNode.md) | Model nodes (any rendered object) | engine/scenery | `Call("ActivateNode")` | name, activate | none documented | doc | `cSceneryRender::Lua_ActivateNode` |
| [ActivateNode](ActivateNode.md) | Animated model | engine/scenery | `Call("ActivateNode")` | name, activate | none documented | doc | `cSceneryRender::Lua_ActivateNode` |
| [ActivateNode](ActivateNode.md) | Scenario-placed animated model | scenario? | `Call("ActivateNode")` | name, activate | none documented | doc | `cSceneryRender::Lua_ActivateNode` |
| [SetText](SetText.md) | Model nodes (any rendered object) | engine/scenery | `Call("SetText")` | text, set | none documented | usage | `cSceneryRender::Lua_SetText` |
| [SetText](SetText.md) | Animated model | engine/scenery | `Call("SetText")` | text, set | none documented | usage | `cSceneryRender::Lua_SetText` |
| [SetText](SetText.md) | Scenario-placed animated model | scenario? | `Call("SetText")` | text, set | none documented | usage | `cSceneryRender::Lua_SetText` |
| [AddTime](AddTime.md) | Animated model | engine/scenery | `Call("AddTime")` | name, time | time remaining in the animation [s] | doc | `cAnimObjectRender::Lua_AddTime` |
| [SetTime](SetTime.md) | Animated model | engine/scenery | `Call("SetTime")` | name, time | time remaining in the animation [s] | doc | `cAnimObjectRender::Lua_SetTime` |
| [Reset](Reset.md) | Animated model | engine/scenery | `Call("Reset")` | name | none documented | doc | `cAnimObjectRender::Lua_Reset` |
| [AddAnimTime](AddAnimTime.md) | Scenario-placed animated model | scenario? | `Call("AddAnimTime")` | name, time | time remaining in the animation [s] | inferred | `cAnimObjectRender::Lua_AddTime` |
| [ResetAnim](ResetAnim.md) | Scenario-placed animated model | scenario? | `Call("ResetAnim")` | name | none documented | inferred | `cAnimObjectRender::Lua_Reset` |
| [PlayAnim](PlayAnim.md) | Scenario-placed animated model | scenario? | `Call("PlayAnim")` | name, loop, speed | none documented | usage | `cScenarioAnimRender::Lua_PlayAnim` |
| [StopAnim](StopAnim.md) | Scenario-placed animated model | scenario? | `Call("StopAnim")` | name | time (s) or -1 | static | `cScenarioAnimRender::Lua_StopAnim` |
| [SetAnimTime](SetAnimTime.md) | Scenario-placed animated model | scenario? | `Call("SetAnimTime")` | name, time (s) | stored time or -1 | static | `cScenarioAnimRender::Lua_SetAnimTime` |
| [GetAnimTime](GetAnimTime.md) | Scenario-placed animated model | scenario? | `Call("GetAnimTime")` | name | time (s) | static | `cScenarioAnimRender::Lua_GetAnimTime` |
| [GetAnimLength](GetAnimLength.md) | Scenario-placed animated model | scenario? | `Call("GetAnimLength")` | name | length (s) or -1 | static | `cScenarioAnimRender::Lua_GetAnimLength` |
| [getNearPosition](getNearPosition.md) | Position/orientation | ? | `Call("getNearPosition")` | none | x [m]; y [m]; z [m] | doc | `cPosOri::Lua_getNearPosition` |
| [setNearPosition](setNearPosition.md) | Position/orientation | ? | `Call("setNearPosition")` | x, y, z | none documented | doc | `cPosOri::Lua_setNearPosition` |
| [Activate](Activate.md) | Point light child | engine/scenery | `Call("<child>:Activate")` | value | none documented | doc | `cPointLightComponent::Lua_Activate` |
| [Activate](Activate.md) | Spot light child | engine/scenery | `Call("<child>:Activate")` | value | none documented | doc | `cSpotLightComponent::Lua_Activate` |
| [SetColour](SetColour.md) | Point light child | engine/scenery | `Call("<child>:SetColour")` | r, g, b | none documented | doc | `cPointLightComponent::Lua_SetColour` |
| [SetColour](SetColour.md) | Spot light child | engine/scenery | `Call("<child>:SetColour")` | r, g, b | none documented | doc | `cSpotLightComponent::Lua_SetColour` |
| [GetColour](GetColour.md) | Point light child | engine/scenery | `Call("<child>:GetColour")` | none | r; g; b | doc | `cPointLightComponent::Lua_GetColour` |
| [GetColour](GetColour.md) | Spot light child | engine/scenery | `Call("<child>:GetColour")` | none | r; g; b | doc | `cSpotLightComponent::Lua_GetColour` |
| [SetRange](SetRange.md) | Point light child | engine/scenery | `Call("<child>:SetRange")` | range | none documented | doc | `cPointLightComponent::Lua_SetRange` |
| [SetRange](SetRange.md) | Spot light child | engine/scenery | `Call("<child>:SetRange")` | range | none documented | doc | `cSpotLightComponent::Lua_SetRange` |
| [GetRange](GetRange.md) | Point light child | engine/scenery | `Call("<child>:GetRange")` | none | light range [m] | doc | `cPointLightComponent::Lua_GetRange` |
| [GetRange](GetRange.md) | Spot light child | engine/scenery | `Call("<child>:GetRange")` | none | light range [m] | doc | `cSpotLightComponent::Lua_GetRange` |
| [SetUmbraAngle](SetUmbraAngle.md) | Spot light child | engine/scenery | `Call("<child>:SetUmbraAngle")` | umbra | none documented | doc | `cSpotLightComponent::Lua_SetUmbraAngle` |
| [GetUmbraAngle](GetUmbraAngle.md) | Spot light child | engine/scenery | `Call("<child>:GetUmbraAngle")` | none | outer cone [degrees] | doc | `cSpotLightComponent::Lua_GetUmbraAngle` |
| [SetPenumbraAngle](SetPenumbraAngle.md) | Spot light child | engine/scenery | `Call("<child>:SetPenumbraAngle")` | penumbra | none documented | doc | `cSpotLightComponent::Lua_SetPenumbraAngle` |
| [GetPenumbraAngle](GetPenumbraAngle.md) | Spot light child | engine/scenery | `Call("<child>:GetPenumbraAngle")` | none | inner cone [degrees] | doc | `cSpotLightComponent::Lua_GetPenumbraAngle` |
| [SendSignalMessage](SendSignalMessage.md) | Signal | signal | `Call("SendSignalMessage")` | message, argument, direction, link, index | signal found; end of track reached | doc | `Network::cSignalComponent::Lua_SendSignalMessage` |
| [SendConsistMessage](SendConsistMessage.md) | Signal | signal | `Call("SendConsistMessage")` | message, argument, direction | none documented | doc | `Network::cSignalComponent::Lua_SendConsistMessage` |
| [SendConsistMessage](SendConsistMessage.md) | Rail vehicle (all) | engine/wagon | `Call("SendConsistMessage")` | message, argument, direction | 1 if there was a next/previous vehicle | doc | `cRailVehicle::Lua_SendConsistMessage` |
| [SendConsistMessage](SendConsistMessage.md) | Engine (adds to rail vehicle) | engine | `Call("SendConsistMessage")` | message, argument, direction | 1 if there was a next/previous vehicle | doc | `cRailVehicle::Lua_SendConsistMessage` |
| [GetNextSignalState](GetNextSignalState.md) | Signal | signal | `Call("GetNextSignalState")` | argument, direction, link, index | state of the next signal, "Go" if none is found | doc | `Network::cSignalComponent::Lua_GetNextSignalState` |
| [GetNextDistantState](GetNextDistantState.md) | Signal | signal | `Call("GetNextDistantState")` | argument, direction, link, index | state | static | `Network::cSignalComponent::Lua_GetNextDistantState` |
| [Set2DMapSignalState](Set2DMapSignalState.md) | Signal | signal | `Call("Set2DMapSignalState")` | state | none documented | doc | `Network::cSignalComponent::Lua_Set2DMapSignalState` |
| [SetSignalState](SetSignalState.md) | Signal | signal | `Call("SetSignalState")` | ignored | none | static | `Network::cSignalComponent::Lua_SetSignalState` |
| [GetConnectedLink](GetConnectedLink.md) | Signal | signal | `Call("GetConnectedLink")` | argument, direction, index | next connected link of the same signal, or -1 | doc | `Network::cSignalComponent::Lua_GetConnectedLink` |
| [GetLinkCount](GetLinkCount.md) | Signal | signal | `Call("GetLinkCount")` | none | number of links, 1-10 | doc | `Network::cSignalComponent::Lua_GetLinkCount` |
| [GetConsistSpeed](GetConsistSpeed.md) | Signal | signal | `Call("GetConsistSpeed")` | none | speed of the consist passing the link [m/s] | doc | `Network::cSignalComponent::Lua_GetConsistSpeed` |
| [GetConsistSpeed](GetConsistSpeed.md) | Level crossing | level crossing | `Call("GetConsistSpeed")` | none | speed of the consist passing the link [m/s] | doc | `Network::cLevelCrossingComponent::Lua_GetConsistSpeed` |
| [GetTrackSpeedLimit](GetTrackSpeedLimit.md) | Signal | signal | `Call("GetTrackSpeedLimit")` | index | track limit at the link [m/s] | doc | `Network::cSignalComponent::Lua_GetTrackSpeedLimit` |
| [GetConsistType](GetConsistType.md) | Signal | signal | `Call("GetConsistType")` | none | the driver's `ServiceClass`: 0 special, 1 light engine, 2 express passenger ... | doc | `Network::cSignalComponent::Lua_GetConsistType` |
| [GetConsistType](GetConsistType.md) | Level crossing | level crossing | `Call("GetConsistType")` | none | the driver's `ServiceClass`: 0 special, 1 light engine, 2 express passenger ... | doc | `Network::cLevelCrossingComponent::Lua_GetConsistType` |
| [GetConsistType](GetConsistType.md) | Rail vehicle (all) | engine/wagon | `Call("GetConsistType")` | none | the driver's `ServiceClass`: 0 special, 1 light engine, 2 express passenger ... | doc | `cRailVehicle::Lua_GetConsistType` |
| [GetConsistType](GetConsistType.md) | Engine (adds to rail vehicle) | engine | `Call("GetConsistType")` | none | the driver's `ServiceClass`: 0 special, 1 light engine, 2 express passenger ... | doc | `cRailVehicle::Lua_GetConsistType` |
| [GetClientData](GetClientData.md) | Signal | signal | `Call("GetClientData")` | none | string | static | `Network::cSignalComponent::Lua_GetClientData` |
| [GetAspectLimitingSpeed](GetAspectLimitingSpeed.md) | Signal | signal | `Call("GetAspectLimitingSpeed")` | none | 0 | static | `Network::cSignalComponent::Lua_GetAspectLimitingSpeed` |
| [GetLinkApproachControl](GetLinkApproachControl.md) | Signal | signal | `Call("GetLinkApproachControl")` | index | 1 if the link's approach control box is ticked | usage | `Network::cSignalComponent::Lua_GetLinkApproachControl` |
| [GetLinkFeatherChar](GetLinkFeatherChar.md) | Signal | signal | `Call("GetLinkFeatherChar")` | index | ASCII code of the first character of the name-of-route fi... | usage | `Network::cSignalComponent::Lua_GetLinkFeatherChar` |
| [GetLinkSpeedLimit](GetLinkSpeedLimit.md) | Signal | signal | `Call("GetLinkSpeedLimit")` | index | value of the speed-of-route field | usage | `Network::cSignalComponent::Lua_GetLinkSpeedLimit` |
| [GetLinkLimitedToYellow](GetLinkLimitedToYellow.md) | Signal | signal | `Call("GetLinkLimitedToYellow")` | index | 1 if the link's limited aspect box is ticked | usage | `Network::cSignalComponent::Lua_GetLinkLimitedToYellow` |
| [GetControlMode](GetControlMode.md) | Signal | signal | `Call("GetControlMode")` | none | mode | static | `Network::cSignalComponent::Lua_GetControlMode` |
| [GetCurrentControlMode](GetCurrentControlMode.md) | Signal | signal | `Call("GetCurrentControlMode")` | none | mode | static | `Network::cSignalComponent::Lua_GetCurrentControlMode` |
| [GetJunctionType](GetJunctionType.md) | Signal | signal | `Call("GetJunctionType")` | none | type | static | `Network::cSignalComponent::Lua_GetJunctionType` |
| [Set2DMapProSignalState](Set2DMapProSignalState.md) | Signal | signal | `Call("Set2DMapProSignalState")` | state | none | static | `Network::cSignalComponent::Lua_Set2DMapProSignalState` |
| [GetId](GetId.md) | Signal | signal | `Call("GetId")` | none | signal ID field | usage | `Network::cSignalComponent::Lua_GetId` |
| [SetCrossingState](SetCrossingState.md) | Level crossing | level crossing | `Call("SetCrossingState")` | state 0-4 | none | static | `Network::cLevelCrossingComponent::Lua_SetCrossingState` |
| [SetEmitterColour](SetEmitterColour.md) | Particle emitter child | engine/scenery | `Call("<child>:SetEmitterColour")` | r, g, b, a | none documented | static | `cEmitterComponent::Lua_SetEmitterColour` |
| [SetEmitterRate](SetEmitterRate.md) | Particle emitter child | engine/scenery | `Call("<child>:SetEmitterRate")` | rate | none documented | static | `cEmitterComponent::Lua_SetEmitterRate` |
| [SetEmitterActive](SetEmitterActive.md) | Particle emitter child | engine/scenery | `Call("<child>:SetEmitterActive")` | active | none documented | static | `cEmitterComponent::Lua_SetEmitterActive` |
| [GetEmitterColour](GetEmitterColour.md) | Particle emitter child | engine/scenery | `Call("<child>:GetEmitterColour")` | none | r; g; b; a | static | `cEmitterComponent::Lua_GetEmitterColour` |
| [GetEmitterRate](GetEmitterRate.md) | Particle emitter child | engine/scenery | `Call("<child>:GetEmitterRate")` | none | emission rate, from the blueprint until set | static | `cEmitterComponent::Lua_GetEmitterRate` |
| [GetEmitterActive](GetEmitterActive.md) | Particle emitter child | engine/scenery | `Call("<child>:GetEmitterActive")` | none | 1 if active, else 0 | static | `cEmitterComponent::Lua_GetEmitterActive` |
| [RestartEmitter](RestartEmitter.md) | Particle emitter child | engine/scenery | `Call("<child>:RestartEmitter")` | none | none documented | static | `cEmitterComponent::Lua_RestartEmitter` |
| [SetInitialVelocityMultiplier](SetInitialVelocityMultiplier.md) | Particle emitter child | engine/scenery | `Call("<child>:SetInitialVelocityMultiplier")` | value | none documented | static | `cEmitterComponent::Lua_SetInitialVelocityMultiplier` |
| [ControlExists](ControlExists.md) | Cab controls | engine | `Call("ControlExists")` | name, index | true if the control exists | doc | `cControlContainer::Lua_ControlExists` |
| [GetControlValue](GetControlValue.md) | Cab controls | engine | `Call("GetControlValue")` | name, index | current value | doc | `cControlContainer::Lua_GetControlValue` |
| [SetControlValue](SetControlValue.md) | Cab controls | engine | `Call("SetControlValue")` | name, index, value | none documented | doc | `cControlContainer::Lua_SetControlValue` |
| [GetControlTargetValue](GetControlTargetValue.md) | Cab controls | engine | `Call("GetControlTargetValue")` | name, index | target value | static | `cControlContainer::Lua_GetControlTargetValue` |
| [SetControlTargetValue](SetControlTargetValue.md) | Cab controls | engine | `Call("SetControlTargetValue")` | name, index, value | none documented | usage | `cControlContainer::Lua_SetControlTargetValue` |
| [GetControlMinimum](GetControlMinimum.md) | Cab controls | engine | `Call("GetControlMinimum")` | name, index | minimum value | doc | `cControlContainer::Lua_GetControlMinimum` |
| [GetControlMaximum](GetControlMaximum.md) | Cab controls | engine | `Call("GetControlMaximum")` | name, index | maximum value | doc | `cControlContainer::Lua_GetControlMaximum` |
| [GetWiperValue](GetWiperValue.md) | Cab controls | engine | `Call("GetWiperValue")` | index, wiper | normalised animation position [0-1] | doc | `cControlContainer::Lua_GetWiperValue` |
| [SetWiperValue](SetWiperValue.md) | Cab controls | engine | `Call("SetWiperValue")` | index, wiper, value | none documented | doc | `cControlContainer::Lua_SetWiperValue` |
| [GetWiperPairCount](GetWiperPairCount.md) | Cab controls | engine | `Call("GetWiperPairCount")` | none | number of wiper pairs | doc | `cControlContainer::Lua_GetWiperPairCount` |
| [IsControlLocked](IsControlLocked.md) | Cab controls | engine | `Call("IsControlLocked")` | name, index | 1 = locked, 0 = unlocked | doc | `cControlContainer::Lua_IsControlLocked` |
| [LockControl](LockControl.md) | Cab controls | engine | `Call("LockControl")` | name, index, locked | none documented | doc | `cControlContainer::Lua_LockControl` |
| [GetIsPlayer](GetIsPlayer.md) | Rail vehicle (all) | engine/wagon | `Call("GetIsPlayer")` | none | 1 = player controlled, 0 = AI | doc | `cRailVehicle::Lua_GetIsPlayer` |
| [GetIsPlayer](GetIsPlayer.md) | Engine (adds to rail vehicle) | engine | `Call("GetIsPlayer")` | none | 1 = player controlled, 0 = AI | doc | `cRailVehicle::Lua_GetIsPlayer` |
| [GetSpeed](GetSpeed.md) | Rail vehicle (all) | engine/wagon | `Call("GetSpeed")` | none | current speed [m/s] | doc | `cRailVehicle::Lua_GetSpeed` |
| [GetSpeed](GetSpeed.md) | Engine (adds to rail vehicle) | engine | `Call("GetSpeed")` | none | current speed [m/s] | doc | `cRailVehicle::Lua_GetSpeed` |
| [GetAcceleration](GetAcceleration.md) | Rail vehicle (all) | engine/wagon | `Call("GetAcceleration")` | none | acceleration [m/s^2] | doc | `cRailVehicle::Lua_GetAcceleration` |
| [GetAcceleration](GetAcceleration.md) | Engine (adds to rail vehicle) | engine | `Call("GetAcceleration")` | none | acceleration [m/s^2] | doc | `cRailVehicle::Lua_GetAcceleration` |
| [GetTotalMass](GetTotalMass.md) | Rail vehicle (all) | engine/wagon | `Call("GetTotalMass")` | none | vehicle mass including cargo [kg] | doc | `cRailVehicle::Lua_GetTotalMass` |
| [GetTotalMass](GetTotalMass.md) | Engine (adds to rail vehicle) | engine | `Call("GetTotalMass")` | none | vehicle mass including cargo [kg] | doc | `cRailVehicle::Lua_GetTotalMass` |
| [GetConsistTotalMass](GetConsistTotalMass.md) | Rail vehicle (all) | engine/wagon | `Call("GetConsistTotalMass")` | none | whole consist mass including cargo [t; docs say kg] | trace | `cRailVehicle::Lua_GetConsistTotalMass` |
| [GetConsistTotalMass](GetConsistTotalMass.md) | Engine (adds to rail vehicle) | engine | `Call("GetConsistTotalMass")` | none | whole consist mass including cargo [t; docs say kg] | trace | `cRailVehicle::Lua_GetConsistTotalMass` |
| [GetConsistLength](GetConsistLength.md) | Rail vehicle (all) | engine/wagon | `Call("GetConsistLength")` | none | consist length [m] | doc | `cRailVehicle::Lua_GetConsistLength` |
| [GetConsistLength](GetConsistLength.md) | Engine (adds to rail vehicle) | engine | `Call("GetConsistLength")` | none | consist length [m] | doc | `cRailVehicle::Lua_GetConsistLength` |
| [GetGradient](GetGradient.md) | Rail vehicle (all) | engine/wagon | `Call("GetGradient")` | none | gradient at the front of the consist [%] | doc | `cRailVehicle::Lua_GetGradient` |
| [GetGradient](GetGradient.md) | Engine (adds to rail vehicle) | engine | `Call("GetGradient")` | none | gradient at the front of the consist [%] | doc | `cRailVehicle::Lua_GetGradient` |
| [GetCurvature](GetCurvature.md) | Rail vehicle (all) | engine/wagon | `Call("GetCurvature")` | none | curve at the front of the consist [m^-1 (as documented)] | doc | `cRailVehicle::Lua_GetCurvature` |
| [GetCurvature](GetCurvature.md) | Engine (adds to rail vehicle) | engine | `Call("GetCurvature")` | none | curve at the front of the consist [m^-1 (as documented)] | doc | `cRailVehicle::Lua_GetCurvature` |
| [GetCurvatureAhead](GetCurvatureAhead.md) | Rail vehicle (all) | engine/wagon | `Call("GetCurvatureAhead")` | displacement | positive = curves right, negative = curves left, relative... [m^-1 (as documented)] | doc | `cRailVehicle::Lua_GetCurvatureAhead` |
| [GetCurvatureAhead](GetCurvatureAhead.md) | Engine (adds to rail vehicle) | engine | `Call("GetCurvatureAhead")` | displacement | positive = curves right, negative = curves left, relative... [m^-1 (as documented)] | doc | `cRailVehicle::Lua_GetCurvatureAhead` |
| [GetTractiveEffort](GetTractiveEffort.md) | Rail vehicle (all) | engine/wagon | `Call("GetTractiveEffort")` | none | proportion of tractive effort in use, 0-100 [%] | doc | `cRailVehicle::Lua_GetTractiveEffort` |
| [GetTractiveEffort](GetTractiveEffort.md) | Engine (adds to rail vehicle) | engine | `Call("GetTractiveEffort")` | none | proportion of tractive effort in use, 0-100 [%] | doc | `cRailVehicle::Lua_GetTractiveEffort` |
| [GetRVNumber](GetRVNumber.md) | Rail vehicle (all) | engine/wagon | `Call("GetRVNumber")` | none | rail vehicle number (string per typings) | doc | `cRailVehicle::Lua_GetRVNumber` |
| [GetRVNumber](GetRVNumber.md) | Engine (adds to rail vehicle) | engine | `Call("GetRVNumber")` | none | rail vehicle number (string per typings) | doc | `cRailVehicle::Lua_GetRVNumber` |
| [SetRVNumber](SetRVNumber.md) | Rail vehicle (all) | engine/wagon | `Call("SetRVNumber")` | number | none documented | doc | `cRailVehicle::Lua_SetRVNumber` |
| [SetRVNumber](SetRVNumber.md) | Engine (adds to rail vehicle) | engine | `Call("SetRVNumber")` | number | none documented | doc | `cRailVehicle::Lua_SetRVNumber` |
| [SetBrakeFailureValue](SetBrakeFailureValue.md) | Rail vehicle (all) | engine/wagon | `Call("SetBrakeFailureValue")` | name, value | none documented | doc | `cRailVehicle::Lua_SetBrakeFailureValue` |
| [SetBrakeFailureValue](SetBrakeFailureValue.md) | Engine (adds to rail vehicle) | engine | `Call("SetBrakeFailureValue")` | name, value | none documented | doc | `cRailVehicle::Lua_SetBrakeFailureValue` |
| [GetNextRestrictiveSignal](GetNextRestrictiveSignal.md) | Rail vehicle (all) | engine/wagon | `Call("GetNextRestrictiveSignal")` | direction, minDistance, maxDistance | -1 = nothing found, 0 = end of track, >0 = signal found; basic state, -1 = invalid, 1 = warning, 2 = red; distance to signal [m]; 2D map pro state, -1 = invalid, 1 = yellow, 2 = double ye... | doc | `cRailVehicle::Lua_GetNextRestrictiveSignal` |
| [GetNextRestrictiveSignal](GetNextRestrictiveSignal.md) | Engine (adds to rail vehicle) | engine | `Call("GetNextRestrictiveSignal")` | direction, minDistance, maxDistance | -1 = nothing found, 0 = end of track, >0 = signal found; basic state, -1 = invalid, 1 = warning, 2 = red; distance to signal [m]; 2D map pro state, -1 = invalid, 1 = yellow, 2 = double ye... | doc | `cRailVehicle::Lua_GetNextRestrictiveSignal` |
| [GetNextSpeedLimit](GetNextSpeedLimit.md) | Rail vehicle (all) | engine/wagon | `Call("GetNextSpeedLimit")` | direction, minDistance, maxDistance | -1 = nothing found, 0 = end of track, 1 = unsigned track ...; limit [m/s]; distance to limit [m] | doc | `cRailVehicle::Lua_GetNextSpeedLimit` |
| [GetNextSpeedLimit](GetNextSpeedLimit.md) | Engine (adds to rail vehicle) | engine | `Call("GetNextSpeedLimit")` | direction, minDistance, maxDistance | -1 = nothing found, 0 = end of track, 1 = unsigned track ...; limit [m/s]; distance to limit [m] | doc | `cRailVehicle::Lua_GetNextSpeedLimit` |
| [GetCurrentSpeedLimit](GetCurrentSpeedLimit.md) | Rail vehicle (all) | engine/wagon | `Call("GetCurrentSpeedLimit")` | component | combined limit, or track limit if component = 1 [m/s (unit assumed from GetNextSpeedLimit)]; signal limit, only if component = 1 [m/s (same assumption)] | doc | `cRailVehicle::Lua_GetCurrentSpeedLimit` |
| [GetCurrentSpeedLimit](GetCurrentSpeedLimit.md) | Engine (adds to rail vehicle) | engine | `Call("GetCurrentSpeedLimit")` | component | combined limit, or track limit if component = 1 [m/s (unit assumed from GetNextSpeedLimit)]; signal limit, only if component = 1 [m/s (same assumption)] | doc | `cRailVehicle::Lua_GetCurrentSpeedLimit` |
| [GetIsNearCamera](GetIsNearCamera.md) | Rail vehicle (all) | engine/wagon | `Call("GetIsNearCamera")` | none | true if the camera is within 4 km | doc | `cRailVehicle::Lua_GetIsNearCamera` |
| [GetIsNearCamera](GetIsNearCamera.md) | Engine (adds to rail vehicle) | engine | `Call("GetIsNearCamera")` | none | true if the camera is within 4 km | doc | `cRailVehicle::Lua_GetIsNearCamera` |
| [GetIsInTunnel](GetIsInTunnel.md) | Rail vehicle (all) | engine/wagon | `Call("GetIsInTunnel")` | none | true if in a tunnel | doc | `cRailVehicle::Lua_GetIsInTunnel` |
| [GetIsInTunnel](GetIsInTunnel.md) | Engine (adds to rail vehicle) | engine | `Call("GetIsInTunnel")` | none | true if in a tunnel | doc | `cRailVehicle::Lua_GetIsInTunnel` |
| [GetIsEngineWithKey](GetIsEngineWithKey.md) | Engine (adds to rail vehicle) | engine | `Call("GetIsEngineWithKey")` | none | true if this is the engine the player controls | doc | `cEngine::Lua_GetIsEngineWithKey` |
| [GetIsDeadEngine](GetIsDeadEngine.md) | Engine (adds to rail vehicle) | engine | `Call("GetIsDeadEngine")` | none | true if the engine is disabled | doc | `cEngine::Lua_GetIsDeadEngine` |
| [SetPowerProportion](SetPowerProportion.md) | Engine (adds to rail vehicle) | engine | `Call("SetPowerProportion")` | index, value | none documented | doc | `cEngine::Lua_SetPowerProportion` |
| [GetFireboxMass](GetFireboxMass.md) | Engine (adds to rail vehicle) | engine | `Call("GetFireboxMass")` | none | firebox mass as a proportion of maximum [0-1] | doc | `cEngine::Lua_GetFireboxMass` |
| [GetFuelLevel](GetFuelLevel.md) | Engine (adds to rail vehicle) | engine | `Call("GetFuelLevel")` | none | level, capacity | static | `cEngine::Lua_GetFuelLevel` |
| [AddTenderWater](AddTenderWater.md) | Engine (adds to rail vehicle) | engine | `Call("AddTenderWater")` | amount | amount added or 0 | static | `cEngine::Lua_AddTenderWater` |
| [GetTenderWaterCurrent](GetTenderWaterCurrent.md) | Engine (adds to rail vehicle) | engine | `Call("GetTenderWaterCurrent")` | none | level | static | `cEngine::Lua_GetTenderWaterCurrent` |
| [GetTenderWaterCapacity](GetTenderWaterCapacity.md) | Engine (adds to rail vehicle) | engine | `Call("GetTenderWaterCapacity")` | none | capacity | static | `cEngine::Lua_GetTenderWaterCapacity` |
| [SubComponentUpdate](SubComponentUpdate.md) | Engine simulation | engine sim | `Call("SubComponentUpdate")` | component, value | none | static | `cEngineSimComponent::Lua_SubComponentUpdate` |
| [Get](Get.md) | Engine simulation | engine sim | `Call("Get")` | component, name | value or nothing | static | `cEngineSimComponent::Lua_Get` |
| [Get](Get.md) | Engine simulation sub-component | engine sim | `Call("Get")` | component, name | value or nothing | static | `cEngineSimSubComponent::Lua_Get` |
| [ApplyTorque](ApplyTorque.md) | Engine simulation | engine sim | `Call("ApplyTorque")` | ignored | none | static | `cEngineSimComponent::Lua_ApplyTorque` |
| [SetFailureValue](SetFailureValue.md) | Engine simulation | engine sim | `Call("SetFailureValue")` | component, name, value | none | static | `cEngineSimComponent::Lua_SetFailureValue` |
| [CheckOverspeed](CheckOverspeed.md) | Engine simulation | engine sim | `Call("CheckOverspeed")` | ignored | none | static | `cEngineSimComponent::Lua_CheckOverspeed` |
| [GetFromArray](GetFromArray.md) | Engine simulation sub-component | engine sim | `Call("GetFromArray")` | table, column, x | number | static | `cEngineSimSubComponent::Lua_GetFromArray` |
| [Set](Set.md) | Engine simulation sub-component | engine sim | `Call("Set")` | component, name, value | none | static | `cEngineSimSubComponent::Lua_Set` |
| [GetInitValue](GetInitValue.md) | Engine simulation sub-component | engine sim | `Call("GetInitValue")` | name | value | static | `cEngineSimSubComponent::Lua_GetInitValue` |
| [BeginUpdate](BeginUpdate.md) | Scripted scenery object | scenery | `Call("BeginUpdate")` | none | none documented | doc | `cScriptComponent::Lua_BeginUpdate` |
| [EndUpdate](EndUpdate.md) | Scripted scenery object | scenery | `Call("EndUpdate")` | none | none documented | doc | `cScriptComponent::Lua_EndUpdate` |
| [SetDebugDisplay](SetDebugDisplay.md) | Scripted scenery object | scenery | `Call("SetDebugDisplay")` | show (0/1) | none | static | `cScriptComponent::Lua_SetDebugDisplay` |
| [SetStateName](SetStateName.md) | Scripted scenery object | scenery | `Call("SetStateName")` | name | none | static | `cScriptComponent::Lua_SetStateName` |
| [GetSimulationTime](GetSimulationTime.md) | Scripted scenery object | scenery | `Call("GetSimulationTime")` | none | simulation time (documented as an integer) [s] | doc | `cScriptComponent::Lua_GetSimulationTime` |
| [IsExpertMode](IsExpertMode.md) | Scripted scenery object | scenery | `Call("IsExpertMode")` | none | 1 = expert controls, 0 = not | doc | `cScriptComponent::Lua_IsExpertMode` |
| [ActivateEntity](ActivateEntity.md) | Any entity | ? | `Call("ActivateEntity")` | active (0/1) | none | static | `cEntity::Lua_ActivateEntity` |
| [GetTargetPos](GetTargetPos.md) | Camera | ? | `Call("GetTargetPos")` | none | x, y, z (m) | static | `cCameraUpdate::Lua_GetTargetPos` |
| [SetParameter](SetParameter.md) | Sound component | engine/wagon | `Call("<child>:SetParameter")` | name, value | none documented | doc | `cSoundComponent::Lua_SetParameter` |
| [SetStatValueInt](SetStatValueInt.md) | AchievementManager | ? | `SysCall("AchievementManager:SetStatValueInt")` | value, name | none | static | `cAchievementManager::Lua_SetStatValueInt` |
| [SetStatValueFloat](SetStatValueFloat.md) | AchievementManager | ? | `SysCall("AchievementManager:SetStatValueFloat")` | value, name | none | static | `cAchievementManager::Lua_SetStatValueFloat` |
| [GetStatValueInt](GetStatValueInt.md) | AchievementManager | ? | `SysCall("AchievementManager:GetStatValueInt")` | name | value | static | `cAchievementManager::Lua_GetStatValueInt` |
| [GetStatValueFloat](GetStatValueFloat.md) | AchievementManager | ? | `SysCall("AchievementManager:GetStatValueFloat")` | name | value | static | `cAchievementManager::Lua_GetStatValueFloat` |
| [ActivateCamera](ActivateCamera.md) | CameraManager | scenario | `SysCall("CameraManager:ActivateCamera")` | name, time | none documented | doc | `cCameraManager::Lua_ActivateCamera` |
| [LookAt](LookAt.md) | CameraManager | scenario | `SysCall("CameraManager:LookAt")` | name | true if found | doc | `cCameraManager::Lua_LookAt` |
| [JumpTo](JumpTo.md) | CameraManager | scenario | `SysCall("CameraManager:JumpTo")` | longitude, latitude, height | true if the camera could move | doc | `cCameraManager::Lua_JumpTo` |
| [GetCurrentPrecipitationType](GetCurrentPrecipitationType.md) | WeatherController | scenario | `SysCall("WeatherController:GetCurrentPrecipitationType")` | none | 0 rain, 1 sleet, 2 hail, 3 snow | doc | `cWeatherController::Lua_GetCurrentPrecipitationType` |
| [GetPrecipitationDensity](GetPrecipitationDensity.md) | WeatherController | scenario | `SysCall("WeatherController:GetPrecipitationDensity")` | none | density [0-1] | doc | `cWeatherController::Lua_GetPrecipitationDensity` |
| [GetPrecipitationSpeed](GetPrecipitationSpeed.md) | WeatherController | scenario | `SysCall("WeatherController:GetPrecipitationSpeed")` | none | vertical fall speed [m/s] | doc | `cWeatherController::Lua_GetPrecipitationSpeed` |
| [SetCurrentWeatherEventChain](SetCurrentWeatherEventChain.md) | WeatherController | scenario | `SysCall("WeatherController:SetCurrentWeatherEventChain")` | name | none documented | doc | `cWeatherController::Lua_SetCurrentWeatherEventChain` |
| [TriggerScenarioFailure](TriggerScenarioFailure.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:TriggerScenarioFailure")` | message | none documented | doc | `cScenarioManager::Lua_TriggerScenarioFailure` |
| [TriggerScenarioComplete](TriggerScenarioComplete.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:TriggerScenarioComplete")` | message | none documented | doc | `cScenarioManager::Lua_TriggerScenarioComplete` |
| [TriggerDeferredEvent](TriggerDeferredEvent.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:TriggerDeferredEvent")` | event, time | false if already scheduled | doc | `cScenarioManager::Lua_TriggerDeferredEvent` |
| [CancelDeferredEvent](CancelDeferredEvent.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:CancelDeferredEvent")` | event | false if no longer scheduled | doc | `cScenarioManager::Lua_CancelDeferredEvent` |
| [BeginConditionCheck](BeginConditionCheck.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:BeginConditionCheck")` | condition | false if already scheduled | doc | `cScenarioManager::Lua_BeginConditionCheck` |
| [EndConditionCheck](EndConditionCheck.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:EndConditionCheck")` | condition | false if no longer scheduled | doc | `cScenarioManager::Lua_EndConditionCheck` |
| [GetConditionStatus](GetConditionStatus.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:GetConditionStatus")` | condition | 0 = not yet met, 1 = succeeded, 2 = failed | doc | `cScenarioManager::Lua_GetConditionStatus` |
| [ShowMessage](ShowMessage.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:ShowMessage")` | title, message, type | none documented | doc | `cScenarioManager::Lua_ShowMessage` |
| [ShowInfoMessageExt](ShowInfoMessageExt.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:ShowInfoMessageExt")` | title, message, time, pos, size, pause | none documented | doc | `cScenarioManager::Lua_ShowInfoMessageExt` |
| [ShowAlertMessageExt](ShowAlertMessageExt.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:ShowAlertMessageExt")` | title, message, time, event | none documented | doc | `cScenarioManager::Lua_ShowAlertMessageExt` |
| [PlayVideoMessage](PlayVideoMessage.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:PlayVideoMessage")` | videoAddress, type, paused, controls, style | none documented | doc | `cScenarioManager::Lua_PlayVideoMessage` |
| [StopVideoMessage](StopVideoMessage.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:StopVideoMessage")` | videoAddress | none documented | doc | `cScenarioManager::Lua_StopVideoMessage` |
| [IsVideoMessagePlaying](IsVideoMessagePlaying.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:IsVideoMessagePlaying")` | videoAddress | true if playing | doc | `cScenarioManager::Lua_IsVideoMessagePlaying` |
| [PlayDialogueSound](PlayDialogueSound.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:PlayDialogueSound")` | filename | none documented | doc | `cScenarioManager::Lua_PlayDialogueSound` |
| [StopDialogueSound](StopDialogueSound.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:StopDialogueSound")` | filename | none documented | doc | `cScenarioManager::Lua_StopDialogueSound` |
| [IsDialogueSoundPlaying](IsDialogueSoundPlaying.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:IsDialogueSoundPlaying")` | filename | 1 if playing | doc | `cScenarioManager::Lua_IsDialogueSoundPlaying` |
| [LookAtControl](LookAtControl.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:LookAtControl")` | controlName, lerpTime, duration, zoom | none documented | doc | `cScenarioManager::Lua_LookAtControl` |
| [RestoreCameraToDefault](RestoreCameraToDefault.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:RestoreCameraToDefault")` | lerpTime | none documented | doc | `cScenarioManager::Lua_RestoreCameraToDefault` |
| [RegisterRecordedMessage](RegisterRecordedMessage.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:RegisterRecordedMessage")` | playCallback, stopCallback, playInstantly | none documented | doc | `cScenarioManager::Lua_RegisterRecordedMessage` |
| [IsAtDestination](IsAtDestination.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:IsAtDestination")` | service, destination | 0 or 1 | static | `cScenarioManager::Lua_IsAtDestination` |
| [GetScenarioTime](GetScenarioTime.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:GetScenarioTime")` | none | time since scenario start [s] | doc | `cScenarioManager::Lua_GetScenarioTime` |
| [GetTimeOfDay](GetTimeOfDay.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:GetTimeOfDay")` | none | time since midnight [s] | doc | `cScenarioManager::Lua_GetTimeOfDay` |
| [FormatString](FormatString.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:FormatString")` | format, ... | string | static | `cScenarioManager::Lua_FormatString` |
| [GetLocalisedString](GetLocalisedString.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:GetLocalisedString")` | key | text | static | `cScenarioManager::Lua_GetLocalisedString` |
| [LockControls](LockControls.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:LockControls")` | none | none documented | doc | `cScenarioManager::Lua_LockControls` |
| [UnlockControls](UnlockControls.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:UnlockControls")` | none | none documented | doc | `cScenarioManager::Lua_UnlockControls` |
| [GetSeason](GetSeason.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:GetSeason")` | none | 0 spring, 1 summer, 2 autumn, 3 winter | doc | `cScenarioManager::Lua_GetSeason` |
| [UnhideDriverInstruction](UnhideDriverInstruction.md) | ScenarioManager | scenario | `SysCall("ScenarioManager:UnhideDriverInstruction")` | index | none documented | doc | `cScenarioManager::Lua_UnhideDriverInstruction` |
| [HighlightControl](HighlightControl.md) | WindowsManager | scenario | `SysCall("WindowsManager:HighlightControl")` | controlName, duration, style | none documented | doc | `cWindowsManager::Lua_HighlightControl` |
| [StopHighlightControl](StopHighlightControl.md) | WindowsManager | scenario | `SysCall("WindowsManager:StopHighlightControl")` | name | 0 or 1 | static | `cWindowsManager::Lua_StopHighlightControl` |

## Callbacks (game calls the script)

| Name | Called by | Script type (inferred) | Args | Returns | Source |
|---|---|---|---|---|---|
| [Initialise](Initialise.md) | script state (all scripts) | all | none | none documented | doc |
| [Update](Update.md) | script state; engine simulation | all | time | none documented | doc |
| [Setup](Setup.md) | engine simulation + sub-component | engine sim | none | none | static |
| [OnControlValueChange](OnControlValueChange.md) | cab controls | engine | name, index, value | none | static |
| [OnCameraEnter](OnCameraEnter.md) | cab controls | engine | cabEnd, passenger | none | IDA |
| [OnCameraLeave](OnCameraLeave.md) | cab controls | engine | none | none | IDA |
| [OnConsistMessage](OnConsistMessage.md) | rail vehicle | engine/wagon | message, argument, direction | none documented | doc |
| [OnCustomSignalMessage](OnCustomSignalMessage.md) | engine | engine | argument | none documented | doc |
| [OnSave](OnSave.md) | consist | engine/wagon? | none | none | static |
| [OnResume](OnResume.md) | consist; scenario manager | engine/wagon?, scenario | none | none | static |
| [OnSignalMessage](OnSignalMessage.md) | signal; network manager; track node; consist | signal (+ engine?) | message, parameter, direction, linkIndex | none documented | doc |
| [OnControlModeChange](OnControlModeChange.md) | signal | signal | mode | none | static |
| [OnConsistPass](OnConsistPass.md) | fixed network objects (signals, mileposts, hazards, platform gates...) | signal / track object | prevFrontDist, prevBackDist, frontDist, backDist, linkIndex | none documented | doc |
| [OnFrontPassForwards](OnFrontPassForwards.md) | fixed network objects | track object | not called | - | static |
| [OnRearPassForwards](OnRearPassForwards.md) | fixed network objects | track object | not called | - | static |
| [OnFrontPassBackwards](OnFrontPassBackwards.md) | fixed network objects | track object | not called | - | static |
| [OnRearPassBackwards](OnRearPassBackwards.md) | fixed network objects | track object | not called | - | static |
| [OnEnter](OnEnter.md) | fixed network objects | track object | not called | - | static |
| [OnExit](OnExit.md) | fixed network objects | track object | not called | - | static |
| [OnApproachControl](OnApproachControl.md) | fixed network objects | signal / track object | not called | - | static |
| [OnConsistApproach](OnConsistApproach.md) | level crossing | level crossing | front, back, speed | none | static |
| [OnEvent](OnEvent.md) | scenario manager | scenario | event | 1 = handled, 0 = unknown event | doc |
| [TestCondition](TestCondition.md) | scenario manager | scenario | condition | 0 = not yet met, 1 = succeeded, 2 = failed | doc |

## Open questions

- Five object types are known from static analysis only: engine simulation, its sub-components, camera, scenario-placed models and sound. No loose script file in this install calls the camera or scenario-placed model functions (`.ap` archives not searched); `SetFailureValue` appears only in steam simulations. `SetParameter` (sound) is named in 40 script files but was not reached.
- `OnJunctionStateChange` appears in the signal guides, but there it is called by the script itself and the binary never looks it up. Treated as a script helper, not a callback.
- The docs' scenario example calls `GetEmitRate`; the registered name is `GetEmitterRate`.
- Four functions documented as true/false return 1/0 (see Types above). Do the others, such as the `Is...` functions?
- Other registration styles may exist beyond the static and startup-built tables scanned so far.
