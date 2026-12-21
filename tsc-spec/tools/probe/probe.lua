-- Probe for S01 and T13. Own code. Runs after a vehicle script's own code (Lua 5.0).
-- Results go out as the name argument of ControlExists: add it, GetSpeed, GetAcceleration,
-- GetGradient and GetConsistTotalMass to `calls` in tsc-hook.ini.
-- No files are written and no control is changed.
do
	local say = function ( key, value )
		Call( "*:ControlExists", "S01 " .. key .. "=" .. tostring( value ), 0 )
	end

	local report = function ()
		say( "version", _VERSION )
		say( "shared", PROBE_MARK )
		PROBE_MARK = 1
		say( "third", string.format( "%.17g", 1 / 3 ) )
		say( "big", string.format( "%.17g", 16777217 + 1 / 1024 ) )
		local a, b = 16777216, 1
		say( "single", a + b == a )
		say( "nested", tostring( string.len( string.rep( "x", 70000 ) ) ) )
		say( "int", tostring( 7 / 2 ) .. " " .. tostring( 4 / 2 ) )
		local line, n = "", 0
		local add = function ( word )
			if string.len( line ) + string.len( word ) > 200 then
				n = n + 1
				say( "names" .. n, line )
				line = ""
			end
			line = line .. " " .. word
		end
		for k, v in pairs( _G ) do
			if type( v ) == "table" and v ~= _G then
				for k2 in pairs( v ) do add( tostring( k ) .. "." .. tostring( k2 ) ) end
			else
				add( tostring( k ) .. ":" .. type( v ) )
			end
		end
		n = n + 1
		say( "names" .. n, line )
		say( "pcall", tostring( pcall( error, "x" ) ) )
		if require then
			local ok, e = pcall( require, "no_such_module" )
			say( "require", tostring( ok ) .. " " .. string.sub( tostring( e ), 1, 180 ) )
		end
		if loadstring then
			local f, e = loadstring( "return 1 + 1" )
			say( "loadstring", f and f() or e )
		end
		if Is64Bit then say( "is64", Is64Bit() ) end
	end

	local oldInitialise, oldUpdate = Initialise, Update
	local done = false
	local clock, count, failed = 0, 0, false

	Initialise = function ()
		if oldInitialise then oldInitialise() end
		Call( "BeginUpdate" )
	end

	Update = function ( time )
		if oldUpdate then oldUpdate( time ) end
		if not done then
			done = true
			local ok, e = pcall( report )
			say( "report", tostring( ok ) .. " " .. tostring( e ) )
		end
		-- One deliberate error after 10 s, in the cars that are not driven.
		clock = clock + time
		if failed then
			count = count + 1
			if count == 1 or count == 100 then say( "aftererror" .. count, clock ) end
		elseif clock > 10 and Call( "GetIsEngineWithKey" ) ~= 1 then
			failed = true
			say( "erroring", clock )
			error( "S01 deliberate error" )
		end
		Call( "GetSpeed" )
		Call( "GetAcceleration" )
		Call( "GetGradient" )
		Call( "GetConsistTotalMass" )
	end
end
