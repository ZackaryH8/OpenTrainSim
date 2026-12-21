-- Probe for S02. Own code. Wagon scripts make no calls until a consist message arrives; this one
-- makes a single harmless call when it starts, so that the hook logs the wagon's `Register` records.
do
	local oldInitialise = Initialise
	Initialise = function ()
		if oldInitialise then oldInitialise() end
		Call( "GetSpeed" )
	end
end
