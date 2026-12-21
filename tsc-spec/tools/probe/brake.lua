-- Brake probe for G06. Own code. Runs after the Class 166 engine script (Lua 5.0), in every car.
-- Each frame it publishes the car's own brake dials as SetControlValue calls on names no
-- control has, so the hook logs the numbers and the game changes nothing. Read them with
--   tq series <file> SetControlValue/P_cyl SetControlValue/P_mr SetControlValue/P_ctl ... --every 0.5
-- Per car: `--script TAG` (three cars, three tags). Add SetControlValue, GetSpeed, GetAcceleration
-- and GetGradient to `calls` in tsc-hook.ini, and Get (for the brake `Get` forms below); leave
-- GetControlValue out.
do
	local oldInitialise, oldUpdate = Initialise, Update

	Initialise = function ()
		if oldInitialise then oldInitialise() end
		Call( "BeginUpdate" )
	end

	local probes = {
		{ "TrainBrakeAssembly", "TrainAirPipePressure" },
		{ "TrainAirPipePressure", "TrainBrakeAssembly" },
		{ "BrakeAssembly", "TrainAirPipePressure" },
		{ "Brake", "TrainAirPipePressure" },
		{ "", "TrainAirPipePressure" },
		{ "TrainBrakeAssembly", "CylinderPressure" },
		{ "TrainBrakeAssembly", "MainResAirPipePressure" },
		{ "TrainBrakeAssembly", "AuxResPressure" },
	}

	local put = function ( name, control )
		Call( "*:SetControlValue", "P_" .. name, 0, Call( "*:GetControlValue", control, 0 ) )
	end

	Update = function ( time )
		if oldUpdate then oldUpdate( time ) end
		put( "cyl", "TrainBrakeCylinderPressureBAR" )
		put( "mr", "MainReservoirPressureBAR" )
		put( "ctl", "TrainBrakeControl" )
		put( "em", "EmergencyBrake" )
		put( "hb", "HandBrake" )
		put( "reg", "Regulator" )
		put( "lever", "ThrottleAndBrake" )
		-- Which form of `Get` reaches the brake? The hook logs each call with its strings and its
		-- result: `tq args <file> Get --ret`, and `tq strings <file> Get ""` for the strings.
		for _, form in ipairs( probes ) do
			Call( "Get", form[1], form[2] )
		end
		Call( "GetSpeed" )
		Call( "GetAcceleration" )
		Call( "GetGradient" )
	end
end
