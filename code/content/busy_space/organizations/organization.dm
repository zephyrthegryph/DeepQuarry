//Datums for different factions that can be used by busy_space
/datum/lore/organization
	var/name = "" as text				// Organization's name
	var/short_name = "" as text			// Organization's shortname (NanoTrasen for "NanoTrasen Incorporated")
	var/acronym = "" as text			// Organization's acronym, e.g. 'NT' for NanoTrasen'.
	var/desc = "" as text				// One or two paragraph description of the organization, but only current stuff.  Currently unused.
	var/history = "" as text			// Historical discription of the organization's origins  Currently unused.
	var/work = "" as text				// Short description of their work, eg "an arms manufacturer"
	var/headquarters = "" as text		// Location of the organization's HQ.  Currently unused.
	var/motto = "" as text				// A motto/jingle/whatever, if they have one.  Currently unused.

	var/list/ship_prefixes /* Some might have more than one! Like NanoTrasen. Value is the mission they perform, e.g. ("ABC" = "mission desc") */ //: list(text = text)

	//how does it work? simple: if you have complex tasks enabled, it goes; PREFIX + TASK_TYPE + FLIGHT_TYPE
	//e.g. NDV = Asset Protection + Patrol + Flight
	//this overrides the standard PREFIX = TASK logic and allows you to use the ship prefix for subfactions (warbands, religions, whatever) within a faction, and define task_types at the faction level
	//task_types are picked from completely at random in air_traffic.dm, much like flight_types, so be careful not to potentially create combos that make no sense!

	var/static/list/task_types = list( //: list(text)
			"logistics",
			"patrol",
			"training",
			"peacekeeping",
			"escort",
			"search and rescue"
			)
	var/list/ship_names //: list(text)
	var/list/added_ship_names /* List of ship names to add to the above, rather than wholesale replacing */ //: list(text)
	var/list/destination_names /* Names of static holdings that the organization's ships visit */ //: list(text)
	var/append_ship_names = FALSE as num

	var/org_type = "neutral" as text		//Valid options are "neutral", "corporate", "government", "system defense", "military, "smuggler", & "pirate"
	var/autogenerate_destination_names = TRUE as num //Pad the destination lists with some extra random ones? see the proc below for info on that

	var/slogans = list("This is a placeholder slogan, ding dong!") /* Advertising slogans. Who doesn't want more obnoxiousness on the radio? Picked at random each time the slogan event fires. This has a placeholder so it doesn't runtime on trying to draw from a 0-length list in the event that new corps are added without full support. */ //: list(text)

/datum/lore/organization/New()
	..()

	if(append_ship_names)
		if(length(added_ship_names))
			// Lore globals can precede per_type attachment. Never append into a shared default.
			ship_names = (islist(ship_names) ? ship_names : build_ship_names()) + added_ship_names

	if(autogenerate_destination_names) // Lets pad out the destination names.
		var/i = rand(20, 30) //significantly increased from original values due to the greater length of rounds

		//known planets and exoplanets, plus fictional ones
		var/list/planets /*: list(text) */ = list(
			/* real planets in our solar system */
			"Earth","Luna","Mars","Titan","Europa",
			/* named exoplanets, god knows if they're habitable */
			"Spe","Arion","Arkas","Orbitar","Dimidium",
			"Galileo","Brahe","Lipperhey","Janssen","Harriot",
			"Aegir","Amateru","Dagon","Meztli","Smertrios",
			"Hypatia","Quijote","Dulcinea","Rocinante","Sancho",
			"Thestias","Saffar","Samh","Majriti","Fortitudo",
			"Draugr","Arber","Tassili","Madriu","Naqaya",
			"Bocaprins","Yanyan","Sissi","Tondra","Eburonia",
			"Drukyul","Yvaga","Naron","Guarani","Mastika",
			"Bendida","Nakanbe","Awasis","Caleuche","Wangshu",
			"Melquiades","Pipitea","Ditso","Asye","Veles",
			"Finlay","Onasilos","Makropolus","Surt","Boinayel",
			"Eyeke","Cayahuanca","Hamarik","Abol","Hiisi",
			"Belisama","Mintome","Neri","Toge","Iolaus",
			"Koyopa","Independence","Ixbalanque","Magor","Fold",
			"Santamasa","Noifasui","Kavian","Babylonia","Bran",
			"Alef","Lete","Chura","Wadirum","Buru",
			"Umbaasaa","Vytis","Peitruss","Trimobe","Baiduri",
			"Ggantija","Cuptor","Xolotl","Isli","Hairu",
			"Bagan","Laligurans","Kereru","Equiano","Albmi",
			"Perwana","Pollera","Tumearandu","Sumajmajta","Haik",
			"Leklsullun","Pirx","Viriato","Aumatex","Negoiu",
			"Teberda","Dopere","Vlasina","Viculus","Kralomoc",
			"Iztok","Krotoa","Halla","Riosar","Samagiya",
			"Isagel","Eiger","Ugarit","Sazum","Maeping",
			"Agouto","Ramajay","Khomsa","Gokturk","Barajeel",
			"Cruinlagh","Mulchatria","Ibirapita","Madalitso",
			/* fictional planets from polarislore */
			"Sif","Kara","Rota","Root","Toledo, New Ohio",
			"Meralar","Adhomai","Binma","Kishar","Anshar",
			"Nisp","Elysium","Sophia, El","New Kyoto",
			"Angessa's Pearl, Exalt's Light","Oasis","Love"
			)

		//existing systems, pruned for duplicates, includes systems that contain suspected or confirmed exoplanets
		var/list/systems /*: list(text) */ = list(
			/* real solar systems, specifically ones that have possible planets */
			"Sol","Alpha Centauri","Sirius","Vega","Tau Ceti",
			"Altair","Epsilon Eridani","Fomalhaut","Mu Arae","Pollux",
			"Wolf 359","Ross 128","Gliese 1061","Luyten's Star","Teegarden's Star",
			"Kapteyn","Wolf 1061","Aldebaran","Proxima Centauri","Kepler-90",
			"HD 10180","HR 8832","TRAPPIST-1","55 Cancri","Gliese 876",
			"Upsilon Andromidae","Mu Arae","WASP-47","82 G. Eridani","Rho Coronae Borealis",
			"Pi Mensae","Beta Pictoris","Gamma Librae","Gliese 667 C","LHS 1140",
			"Phact",
			/* fictional systems from Polaris and other sources*/
			"Zhu Que","Oasis","Vir","Gavel","Ganesha",
			"Sidhe","New Ohio","Parvati","Mahi-Mahi","Nyx",
			"New Seoul","Kess-Gendar","Raphael","El","Eutopia",
			/* skrell */
			"Qerr'valis","Harr'Qak","Qerrna-Lakirr","Kauq'xum",
			/* tajaran */
			"Rarkajar","Arrakthiir","Mesomori",
			/* other */
			"Vazzend","Thoth","Jahan's Post","Silk","New Singapore",
			"Stove","Viola","Isavau's Gamble","Samsara",
			"Vounna","Relan","Whythe","Exalt's Light","Van Zandt",
			/* generic territories */
			"deep space",
			"Commonwealth space",
			"Commonwealth territory",
			"ArCon space",
			"ArCon territory",
			"independent space",
			"a demilitarized zone",
			"Elysian space",
			"Elysian territory",
			"Salthan space",
			"Salthan territory",
			"Skrell space",
			"Skrell territories",
			"Tajaran space",
			"Hegemonic space",
			"Hegemonic territory"
			)
		var/list/owners /*: list(text) */ = list("a government", "a civilian", "a corporate", "a private", "an independent", "a military")
		var/list/purpose /*: list(text) */ = list("an exploration", "a trade", "a research", "a survey", "a military", "a mercenary", "a corporate", "a civilian", "an independent")

		//unique or special locations
		var/list/unique /*: list(text) */ = list("the Jovian subcluster","Isavau International Spaceport","Terminus Station","Casini's Reach","the Shelf flotilla","the Ue'Orsi flotilla","|Heaven| Orbital Complex, Alpha Centauri","the |Saint Columbia| Complex")

		var/list/orbitals /*: list(text) */ = list("[pick(owners)] shipyard","[pick(owners)] dockyard","[pick(owners)] station","[pick(owners)] vessel","a habitat","[pick(owners)] refinery","[pick(owners)] research facility","an industrial platform","[pick(owners)] installation")
		var/list/surface /*: list(text) */ = list("a colony","a settlement","a trade outpost","[pick(owners)] supply depot","a fuel depot","[pick(owners)] installation","[pick(owners)] research facility")
		var/list/deepspace /*: list(text) */ = list("[pick(owners)] asteroid base","a freeport","[pick(owners)] shipyard","[pick(owners)] dockyard","[pick(owners)] station","[pick(owners)] vessel","[pick(owners)] habitat","a trade outpost","[pick(owners)] supply depot","a fuel depot","[pick(owners)] installation","[pick(owners)] research facility")
		var/list/frontier /*: list(text) */ = list("[pick(purpose)] [pick("ship","vessel","outpost")]","a waystation","an outpost","a settlement","a colony")

		//patterns; orbital ("an x orbiting y"), surface ("an x on y"), deep space ("an x in y"), the frontier ("an x on the frontier")
		//biased towards inhabited space sites
		while(i)
			LAZYINITLIST(destination_names); destination_names.Add("[pick("[pick(orbitals)] orbiting [pick(planets)]","[pick(surface)] on [pick(planets)]","[pick(deepspace)] in [pick(systems)]",20;"[pick(unique)]",30;"[pick(frontier)] on the frontier")]")
			i--
		//extensive rework for a much greater degree of variety compared to the old system, lists now include known exoplanets and star systems currently suspected or confirmed to have exoplanets

/datum/lore/organization/tsc/ftu
	name = "Free Trade Union"
	short_name = "Trade Union"
	acronym = "FTU"
	desc = "The Free Trade Union is different from other transtellar companies in that they are not just a company; rather, they are a big conglomerate of various traders and merchants from all over the galaxy. The FTU is also partially responsible for many of the large scale 'freeport' trade stations across the known galaxy, even in non-human space. Generally, they are multi-purpose stations but they always keep areas filled with duty-free shops, where almost anything you can imagine can be found - so long as it's not outrageously illegal or hideously expensive.<br><br>They are the creators of the Tradeband language, created specially for being a lingua franca where every merchant can understand each other independent of language or nationality.<br><br>The Union doesn't maintain a particularly large fleet of its own; most members are card-carrying independents who fly under their own flags. When you do see a Union ship (they usually operate under the names of historic merchants) you can be assured that it's tending to something that the Union sees as being of the utmost importance to its interests."
	history = ""
	work = ""
	headquarters = ""
	motto = ""

	org_type = "corporate"
	slogans = list(
			"The FTU. We look out for the little guy.",
			"There's no Trade like Free Trade.",
			"There's no Union like the Free Trade Union.",
			"Join the Free Trade Union. Because anything worth doing, is worth doing for money." //rule of acquisition #13
			)
	ship_prefixes = list("FTV" = "a general operations", "FTRP" = "a trade protection", "FTRR" = "a piracy suppression", "FTLV" = "a logistical support", "FTTV" = "a mercantile", "FTDV" = "a market establishment")
	//famous merchants and traders, taken from Civ6's Great Merchants, plus the TSC's founder
	append_ship_names = TRUE
	added_ship_names = list(
			"Isaac Adler",
			"Colaeus",
			"Marcus Licinius Crassus",
			"Zhang Qian",
			"Irene of Athens",
			"Marco Polo",
			"Piero de' Bardi",
			"Giovanni de' Medici",
			"Jakob Fugger",
			"Raja Todar Mal",
			"Adam Smith",
			"John Jacob Astor",
			"John Spilsbury",
			"John Rockefeller",
			"Sarah Breedlove",
			"Mary Katherine Goddard",
			"Helena Rubenstein",
			"Levi Strauss",
			"Melitta Bentz",
			"Estee Lauder",
			"Jamsetji Tata",
			"Masaru Ibuka",
			)
	destination_names = list(
			"a Free Trade Union office",
			"FTU HQ"
			)

/datum/lore/organization/tsc/mbt
	name = "Major Bill's Transportation"
	short_name = "Major Bill's"
	acronym = "MBT"
	desc = "The most popular courier service and starliner, Major Bill's is an unassuming corporation whose greatest asset is their low cost and brand recognition. Major Bill's is known, perhaps unfavorably, for its mascot, Major Bill, a cartoonish military figure that spouts quotable slogans. Their main slogan, featured at least once in all their advertising, is \"With Major Bill's, you won't pay major bills!\", an earworm much of the galaxy longs to forget. \
	<br><br> \
	Their ships are named after some of Earth's greatest rivers."
	history = ""
	work = "courier and passenger transit"
	headquarters = "Mars, Sol"
	motto = "With Major Bill's, you won't pay major bills!"

	org_type = "corporate"
	slogans = list(
			"With Major Bill's, you won't pay major bills!",
			"Major Bill's - Private Couriers - General Shipping!",
			"Major Bill's got you covered, now get out there!"
			)
	ship_prefixes = list("TTV" = "a secure data courier")
	//ship names: big rivers
	append_ship_names = TRUE
	added_ship_names = list (
			"Nile",
			"Kagera",
			"Nyabarongo",
			"Mwogo",
			"Rukarara",
			"Amazon",
			"Ucayali",
			"Tambo",
			"Ene",
			"Mantaro",
			"Yangtze",
			"Mississippi",
			"Missouri",
			"Jefferson",
			"Beaverhead",
			"Red Rock",
			"Hell Roaring",
			"Yenisei",
			"Angara",
			"Yelenge",
			"Ider",
			"Ob",
			"Irtysh",
			"Rio de la Plata",
			"Parana",
			"Rio Grande",
			"Congo",
			"Chambeshi",
			"Amur",
			"Argun",
			"Kherlen",
			"Lena",
			"Mekong",
			"Mackenzie",
			"Peace",
			"Finlay",
			"Niger",
			"Brahmaputra",
			"Tsangpo",
			"Murray",
			"Darling",
			"Culgoa",
			"Balonne",
			"Condamine",
			"Tocantins",
			"Araguaia",
			"Volga"
			)
	destination_names = list(
			"Major Bill's Transportation HQ on Mars",
			"a Major Bill's warehouse",
			"a Major Bill's distribution center",
			"a Major Bill's supply depot"
			)

/datum/lore/organization/tsc/grayson
	name = "Grayson Manufactories Ltd."
	short_name = "Grayson"
	acronym = "GM"
	desc = "Grayson Manufactories Ltd. is one of the oldest surviving TSCs, having been in 'the biz' almost since mankind began to colonize the rest of the Sol system and thus exploit abundant 'extraterrestrial' resources. Where many choose to go into the high end markets, however, Grayson makes their money by providing foundations for other businesses; they run some of the largest mining and refining operations in all of human-inhabited space. Ore is hauled out of Grayson-owned mines, transported on Grayson-owned ships, and processed in Grayson-owned refineries, then sold by Grayson-licensed vendors to other industries. Several of their relatively newer ventures include heavy industrial equipment, which has earned a reputation for being surprisingly reliable.<br><br>Grayson may maintain a neutral stance towards their fellow TSCs, but can be quite aggressive in the markets that it already holds. A steady stream of rumors suggests they're not shy about engaging in industrial sabotage or calling in strikebreakers, either. \
	<br><br> \
	Fitting their 'down to earth' reputation, Grayson's corporate fleet uses the names of various forms of rock and mineral to identify their vessels."
	history = ""
	work = ""
	headquarters = "Mars, Sol"
	motto = ""

	org_type = "corporate"
	slogans = list(
			"Grayson Mining - It's An Ore Effort, For The War Effort!",
			"Grayson Mining - Winning The War On Ore!",
			"Grayson Mining - Come On Down To Our Ore Chasm!"
			)
	ship_prefixes = list("GMV" = "a general operations", "GMT" = "a transport", "GMR" = "a resourcing", "GMS" = "a surveying", "GMH" = "a bulk transit")
	//rocks
	append_ship_names = TRUE
	added_ship_names = list(
			"Adakite",
			"Andesite",
			"Basalt",
			"Basanite",
			"Diorite",
			"Dunite",
			"Gabbro",
			"Granite",
			"Harzburgite",
			"Ignimbrite",
			"Kimberlite",
			"Komatiite",
			"Norite",
			"Obsidian",
			"Pegmatite",
			"Picrite",
			"Pumice",
			"Rhyolite",
			"Scoria",
			"Syenite",
			"Tachylyte",
			"Wehrlite",
			"Arkose",
			"Chert",
			"Dolomite",
			"Flint",
			"Laterite",
			"Marl",
			"Oolite",
			"Sandstone",
			"Shale",
			"Anthracite",
			"Gneiss",
			"Granulite",
			"Mylonite",
			"Schist",
			"Skarn",
			"Slate"
			)
	destination_names = list(
			"our headquarters on Mars",
			"one of our manufacturing complexes",
			"one of our mining installations"
			)

/datum/lore/organization/tsc/aether
	name = "Aether Atmospherics & Recycling"
	short_name = "Aether"
	acronym = "AAR"
	desc = "Aether Atmospherics and Recycling is the prime maintainer and provider of atmospherics systems across both the many ships that navigate the vast expanses of space, and the life support on current and future Human colonies. The byproducts from the filtration of atmospheres across the galaxy are then resold for a variety of uses to those willing to buy. With the nature of their services, most work they do is contracted for construction of these systems, or staffing to maintain them for colonies across human space. \
	<br><br> \
	Somewhat unimaginatively, Aether has adopted the names of various types of weather for their fleet."
	history = ""
	work = ""
	headquarters = ""
	motto = "Dum spiro spero"

	org_type = "corporate"
	slogans = list(
			"Aether A&R - We're Absolutely Breathtaking.",
			"Aether A&R - You Can Breathe Easy With Us!",
			"Aether A&R - The SolCom's #1 Environmental Systems Provider."
			)
	ship_prefixes = list("AARV" = "a general operations", "AARE" = "a resource extraction", "AARG" = "a gas transport", "AART" = "a transport")
	//weather systems/patterns
	append_ship_names = TRUE
	added_ship_names = list (
			"Cloud",
			"Nimbus",
			"Fog",
			"Vapor",
			"Haze",
			"Smoke",
			"Thunderhead",
			"Veil",
			"Steam",
			"Mist",
			"Noctilucent",
			"Nacreous",
			"Cirrus",
			"Cirrostratus",
			"Cirrocumulus",
			"Aviaticus",
			"Altostratus",
			"Altocumulus",
			"Stratus",
			"Stratocumulus",
			"Cumulus",
			"Fractus",
			"Asperitas",
			"Nimbostratus",
			"Cumulonimbus",
			"Pileus",
			"Arcus"
			)
	destination_names = list(
			"Aether HQ",
			"a gas mining orbital",
			"a liquid extraction plant"
			)

/datum/lore/organization/tsc/focalpoint
	name = "Focal Point Energistics"
	short_name = "Focal Point"
	acronym = "FPE"
	desc = "Focal Point Energistics is an electrical engineering solutions firm originally formed as a conglomerate of Earth power companies and affiliates. Focal Point manufactures and distributes vital components in modern power grids, such as TEGs, PSUs and their specialty product, the SMES. The company is often consulted and contracted by larger organisations due to their expertise in their field.\
	<br><br> \
	Keeping in theme with the other big TSCs, Focal's fleet (which is comprised almost entirely of transports and engineering vessels) uses the names of electrical engineers."
	history = ""
	work = ""
	headquarters = ""
	motto = ""

	org_type = "corporate"
	slogans = list(
			"Focal Point Energistics - Sustainable Power for a Sustainable Future.",
			"Focal Point Energistics - Powering The Future Before It Even Happens.",
			"Focal Point Energistics - Let There Be Light."
			)
	ship_prefixes = list("FPV" = "a general operations", "FPH" = "a transport", "FPC" = "an energy relay", "FPT" = "a fuel transport")
	//famous electrical engineers
	append_ship_names = TRUE
	added_ship_names = list (
			"Erlang",
			"Blumlein",
			"Taylor",
			"Bell",
			"Reeves",
			"Bennett",
			"Volta",
			"Blondel",
			"Beckman",
			"Hirst",
			"Lamme",
			"Bright",
			"Armstrong",
			"Ayrton",
			"Bardeen",
			"Fuller",
			"Boucherot",
			"Brown",
			"Brush",
			"Burgess",
			"Camras",
			"Crompton",
			"Deprez",
			"Elwell",
			"Entz",
			"Faraday",
			"Halas",
			"Hounsfield",
			"Immink",
			"Laithwaite",
			"McKenzie",
			"Moog",
			"Moore",
			"Pierce",
			"Ronalds",
			"Shallenberger",
			"Siemens",
			"Spencer",
			"Tesla",
			"Yablochkov",
			)
	destination_names = list(
			"Focal Point HQ"
			)

/datum/lore/organization/tsc/starlanes
	name = "StarFlight Inc."
	short_name = "StarFlight"
	acronym = "SFI"
	desc = "Founded in 2137 by Astara Junea, StarFlight Incorporated is now one of the biggest passenger liner businesses in human-occupied space and has even begun breaking into alien markets -  all despite a rocky start, and several high-profile ship disappearances and shipjackings. With space traffic at an all-time high, it's a depressing reality that SFI's incidents are just a tiny drop in the bucket compared to everything else going on. \
	<br><br> \
	SFI's fleet is, somewhat endearingly, named after various species of bird, though the designation <i>Pigeon</i> was removed from the lineup after a particularly unusual chain of events involving a business liner. For reasons that have continued to remain unclear since the company's foundation, SFI vessels are permitted to use the same high-level identifier pattern as governmental vessels."
	history = ""
	work = "luxury, business, and economy passenger flights"
	headquarters = "Spin Aerostat, Jupiter"
	motto = "Sic itur ad astra"

	org_type = "corporate"
	slogans = list(
			"StarFlight - travel the stars.",
			"StarFlight - bringing you to new horizons.",
			"StarFlight - getting you where you need to be since 2137."
			)
	ship_prefixes = list("SFI-X" = "a VIP liner", "SFI-L" = "a luxury liner", "SFI-B" = "a business liner", "SFI-E" = "an economy liner", "SFI-M" = "a wedding", "SFI-O" = "a marketing", "SFI-S" = "a safari", "SFI-A" = "an aquatic adventure")
	ship_names = list(	//birbs
			"Rhea",
			"Ostrich",
			"Cassowary",
			"Emu",
			"Kiwi",
			"Duck",
			"Swan",
			"Chachalaca",
			"Curassow",
			"Guan",
			"Guineafowl",
			"Pheasant",
			"Turkey",
			"Francolin",
			"Loon",
			"Penguin",
			"Grebe",
			"Flamingo",
			"Stork",
			"Ibis",
			"Heron",
			"Pelican",
			"Spoonbill",
			"Shoebill",
			"Gannet",
			"Cormorant",
			"Osprey",
			"Kite",
			"Hawk",
			"Falcon",
			"Hummingbird",
			"Toucan",
			"Caracara"
			)
	destination_names = list(
			"a resort planet",
			"a beautiful ring system",
			"a ski-resort world",
			"an ocean resort planet",
			"a desert resort world",
			"an arctic retreat"
			)

/datum/lore/organization/tsc/oculum
	name = "Oculum Broadcasting Network"
	short_name = "Oculus"
	acronym = "OBN"
	desc = "Oculum owns approximately 30% of Sol-wide news networks, including microblogging aggregate sites, network and comedy news, and even old-fashioned newspapers. Staunchly apolitical, they specialize in delivering the most popular news available- which means telling people what they already want to hear. Oculum is a specialist in branding, and most people don't know that the reactionary Daedalus Dispatch newsletter and the radically transhuman Liquid Steel webcrawler are controlled by the same organization."
	history = ""
	work = "news media"
	headquarters = ""
	motto = "News from all across the spectrum"

	org_type = "corporate"
	slogans = list(
			"Oculum - All News, All The Time.",
			"Oculum - We Keep An Eye Out.",
			"Oculum - Nothing But The Truth.",
			"Oculum - Your Eye On The Galaxy."
			)
	ship_prefixes = list("OBV" = "a general operations")
	destination_names = list(
			"Oculus HQ"
			)

/datum/lore/organization/tsc/centauriprovisions
	name = "Centauri Provisions"
	short_name = "Centauri"
	acronym = "ACP"
	desc = "Headquartered in Alpha Centauri, Centauri Provisions made a name in the snack-food industry primarily by being the first to focus on colonial holdings. The various brands of Centauri snackfoods are now household names, from SkrellSnax to Space Mountain Wind to the ubiquitous and supposedly-edible Bread Tube, and they are well known for targeting as many species as possible with each brand (which, some will argue, is at fault for some of those brands being rather bland in taste and texture). Their staying power is legendary, and many spacers have grown up on a mix of their cheap crap and protein shakes."
	history = ""
	work = "catering, food, drinks"
	headquarters = "Alpha Centauri"
	motto = "The largest brands of food and drink - most of them are Centauri."

	org_type = "corporate"
	slogans = list(
			"Centauri Provisions Bread Tubes - They're Not Just Edible, They're |Breadible!|",
			"Centauri Provisions SkrellSnax - Not |Just| For Skrell!",
			"Centauri Provisions Space Mountain Wind - It'll Take Your |Breath| Away!",
			"Centauri Provisions Syndi-Cakes - A Taste So Good You'll Swear It's |Illegal|!",
			"Centauri Provisions Tuna Snax - There's Nothing |Fishy| Going On Here!"
			)
	ship_prefixes = list("CPTV" = "a transport", "CPCV" = "a catering", "CPRV" = "a resupply", "CPV" = "a general operations")
	destination_names = list(
			"Centauri Provisions HQ",
			"a Centauri Provisions depot",
			"a Centauri Provisions warehouse"
			)

/datum/lore/organization/tsc/einstein
	name = "Einstein Engines"
	short_name = "Einstein"
	acronym = "EEN"
	desc = "Einstein is an old company that has survived through rampant respecialization. In the age of phoron-powered exotic engines and ubiquitous solar power, Einstein makes its living through the sale of engine designs for power sources it has no access to, and emergency fission or hydrocarbon power supplies. Accusations of corporate espionage against research-heavy corporations like NanoTrasen and its chief rival Focal Point are probably unfounded. Probably."
	history = ""
	work = "catering, food, drinks"
	headquarters = ""
	motto = "Engine designs, emergency generators, and old memories"

	org_type = "corporate"
	slogans = list(
			"Einstein Engines - you don't have to be Einstein to use |our| engines!",
			"Einstein Engines - bringing power to the people.",
			"Einstein Engines - because it's the smart thing to do."
			)
	ship_prefixes = list("EETV" = "a transport", "EERV" = "a research", "EEV" = "a general operations")
	destination_names = list(
			"Einstein HQ"
			)

/datum/lore/organization/tsc/wulf
	name = "Wulf Aeronautics"
	short_name = "Wulf Aero"
	acronym = "WUFA"
	desc = "Wulf Aeronautics is the chief producer of transport and hauling spacecraft. A favorite contractor of the CWS, Wulf manufactures most of their diplomatic and logistics craft, and does a brisk business with most other TSCs. The quiet reliance of the economy on their craft has kept them out of the spotlight and uninvolved in other corporations' back-room dealings; nobody is willing to try to undermine Wulf Aerospace in case it bites them in the ass, and everyone knows that trying to buy out the company would start a bidding war from which nobody would escape the PR fallout."
	history = ""
	work = "starship construction"
	headquarters = ""
	motto = "We build it - you fly it"

	org_type = "corporate"
	slogans = list(
			"Wulf Aeronautics. We build it - you fly it.",
			"Wulf Aeronautics, the Commonwealth's favorite shipwrights.",
			"Wulf Aeronautics, building tomorrow's ships today."
			)
	ship_prefixes = list("WAFV" = "a freight", "WARV" = "a repair", "WAV" = "a general operations", "WALV" = "a logistics")
	destination_names = list(
			"Wulf Aeronautics HQ",
			"a Wulf Aeronautics supply depot",
			"a Wulf Aeronautics Shipyard"
			)

/datum/lore/organization/tsc/gilthari
	name = "Gilthari Exports"
	short_name = "Gilthari"
	acronym = "GEX"
	desc = "Gilthari is Sol's premier supplier of luxury goods, specializing in extracting money from the rich and successful that aren't already their own shareholders. Their largest holdings are in gambling, but they maintain subsidiaries in everything from VR equipment to luxury watches. Their holdings in mass media are a smaller but still important part of their empire. Gilthari is known for treating its positronic employees very well, sparking a number of conspiracy theories. The gorgeous FBP model that Gilthari provides them is a symbol of the corporation's wealth and reach ludicrous prices when available on the black market, with legal ownership of the chassis limited, by contract, to employees.<br><br>In fitting with their heritage, Gilthari ships are named after precious stones."
	history = ""
	work = "luxury goods"
	headquarters = ""
	motto = ""

	org_type = "corporate"
	slogans = list(
			"Why choose |luxury| when you can choose |Gilthari|?",
			"|Gilthari|. Because |you're| worth it.",
			"|Gilthari|. Why settle for |anything| less?"
			)
	ship_prefixes = list("GETV" = "a transport", "GECV" = "a luxury catering", "GEV" = "a general operations")
	//precious stones
	ship_names = list(
			"Afghanite",
			"Agate",
			"Alexandrite",
			"Amazonite",
			"Amber",
			"Amethyst",
			"Ametrine",
			"Andalusite",
			"Aquamarine",
			"Azurite",
			"Benitoite",
			"Beryl",
			"Carnelian",
			"Chalcedony",
			"Chrysoberyl",
			"Chrysoprase",
			"Citrine",
			"Coral",
			"Danburite",
			"Diamond",
			"Emerald",
			"Fluorite",
			"Garnet",
			"Heliodor",
			"Iolite",
			"Jade",
			"Jasper",
			"Lapis Lazuli",
			"Malachite",
			"Moldavite",
			"Moonstone",
			"Obsidian",
			"Onyx",
			"Orthoclase",
			"Pearl",
			"Peridot",
			"Quartz",
			"Ruby",
			"Sapphire",
			"Scapolite",
			"Selenite",
			"Serpentine",
			"Sphalerite",
			"Sphene",
			"Spinel",
			"Sunstone",
			"Tanzanite",
			"Topaz",
			"Tourmaline",
			"Turquoise",
			"Zircon"
			)
	destination_names = list(
			"Gilthari HQ",
			"a GE supply depot",
			"a GE warehouse",
			"a GE-owned luxury resort"
			)

/datum/lore/organization/tsc/coyotecorp
	name = "Coyote Salvage Corp."
	short_name = "Coyote Salvage"
	acronym = "CSC"
	desc = "The threat of Kessler Syndrome ever looms in this age of spaceflight, and it's only thanks to the dedication and hard work of unionized salvage groups like the Coyote Salvage Corporation that the spacelanes are kept clear and free of wrecks and debris. Painted in that distinctive industrial yellow, their fleets of roaming scrappers are contracted throughout civilized space and the frontier alike to clean up space debris. Some may look down on them for handling what would be seen as garbage and discarded scraps, but as far as the CSC is concerned everything would grind to a halt (or more accurately, rapidly expand in a cloud of red-hot scrap metal) without their tender care and watchful eyes.\
	<br><br> \
	Many spacers turn to join the ranks of the Salvage Corps when times are lean, or when they need a quick buck. The work is dangerous and the hours are long, but the benefits are generous and you're paid by what you salvage so if you've an eye for appraising scrap you can turn a good profit. For those who dedicate their lives to the work, they can become kings of the scrapheap and live like royalty. \
	<br><br> \
	CSC Contractors are no strangers to conflict either, often having to deal with claimjumpers and illegal salvage operations - or worse, the vox."
	history = ""
	work = "salvage and shipbreaking"
	headquarters = "N/A"
	motto = "one man's trash is another man's treasure"

	org_type = "corporate"
	slogans = list(
			"Coyote Salvage Corp. 'cause your trash ain't gonna clean itself.",
			"Coyote Salvage Corp. 'cause one man's trash is another man's treasure.",
			"Coyote Salvage Corp. We'll take your scrap - but not your crap."
			)
	ship_prefixes = list("CRV" = "a recovery", "CTV" = "a transport", "CSV" = "a shipbreaking", "CHV" = "a towing")
	//mostly-original, maybe some references, and more than a few puns
	append_ship_names = TRUE
	added_ship_names = list(
			"Road Hog",
			"Mine, Not Yours",
			"Legal Salvage",
			"Barely Legal",
			"One Man's Trash",
			"Held Together By Tape And Dreams",
			"Ventilated Vagrant",
			"Half A Wing And A Prayer",
			"Scrap King",
			"Make Or Break",
			"Lead Into Gold",
			"Under New Management",
			"Pride of Centauri",
			"Long Haul",
			"Argonaut",
			"Desert Nomad",
			"Non-Prophet Organization",
			"Kessler Syndrome Candidate",
			"Rest In Pieces",
			"Sweep Dreams",
			"Home Sweep Home",
			"Atomic Broom",
			"Ship Broken",
			"Rarely Sober",
			"Barely Coherent",
			"Piece Of Mind",
			"War And Pieces",
			"Bits 'n' Bobs",
			"Home Wrecker",
			"T-Wrecks",
			"Dust Bunny",
			"No Gears No Glory",
			"Two Drink Minimum",
			"Three Drinks In",
			"The Almighty Janitor",
			"Wreckless Endangerment",
			"Scarab"
			)
	destination_names = list (
			"a frontier scrapyard",
			"a trashbelt",
			"a local salvage yard",
			"a nearby system"
			)

/datum/lore/organization/tsc/chimera
	name = "Chimera Genetics Corp."
	short_name = "Chimera Genetics"
	acronym = "CGC"
	desc = "With the rise of personal body modification, companies specializing in this field were bound to spring up as well. The Chimera Genetics Corporation, or CGC, is one of the largest and most successful competitors in this ever-evolving and ever-adapting field. They originally made a foothold in the market through designer flora and fauna such as \"factory plants\" and \"fabricowtors\"; imagine growing high-strength carbon nanotubes on vines, or goats that can be milked for a substance with the tensile strength of spider silk. Once they had more funding? Chimera aggressively expanded into high-end designer bodies, both vat-grown-from-scratch and modification of existing bodies via extensive therapy procedures. Their best-known designer critter is the <i>Drake</i> line; hardy, cold-tolerant \'furred lizards\' that are unflinchingly loyal to their contract-holders. Drakes find easy work in heavy industries and bodyguard roles, despite constant lobbying from bioconservatives to, quote, \"keep these \"meat drones\" from taking jobs away from regular people.\" \
	<br><br> \
	Some things never change. \
	<br><br> \
	Unsurprisingly, Chimera names their ships after mythological creatures."
	history = ""
	work = "designer bodies and bioforms"
	headquarters = "Titan, Sol"
	motto = "the whole is greater than the sum of its parts"

	org_type = "corporate"
	slogans = list(
			"Chimera Genetics. Find your true self today!",
			"Chimera Genetics. Bring us your genes and we'll clean them right up.",
			"Chimera Genetics. Better bodies for a better tomorrow."
			)
	ship_prefixes = list("CGV" = "a general operations", "CGT" = "a delivery", "CGH" = "a medical")
	//edgy mythological critters!
	ship_names = list(
			"Bandersnatch",
			"Banshee",
			"Basilisk",
			"Black Dog",
			"Centaur",
			"Cerberus",
			"Charybdis",
			"Chimera",
			"Cyclops",
			"Cynocephalus",
			"Demon",
			"Daemon",
			"Dragon",
			"Echidna",
			"Ghoul",
			"Goblin",
			"Golem",
			"Gorgon",
			"Griffin",
			"Hekatonchires",
			"Hobgoblin",
			"Hydra",
			"Imp",
			"Ladon",
			"Loup-Garou",
			"Manticore",
			"Medusa",
			"Minotaur",
			"Naga",
			"Nosferatu",
			"Ogre",
			"Pegasus",
			"Sasquatch",
			"Scylla",
			"Shade",
			"Siren",
			"Sphinx",
			"Titan",
			"Typhon",
			"Valkyrie",
			"Vampir",
			"Venrir",
			"Wendigo",
			"Werewolf",
			"Wraith"
			)
	destination_names = list (
			"Chimera HQ, Titan",
			"a Chimera research lab"
			)

//////////////////////////////////////////////////////////////////////////////////

// Other
/datum/lore/organization/other/independent
	name = "Independent Pilots Association"
	short_name = "Independent"
	acronym = "IPA"
	desc = "Though less common now than they were in the decades before the Sol Economic Organization took power, independent pilots and traders remain an important part of the galactic economy, owing in no small part to protective tariffs established by the Free Trade Union in the late twenty-second century. Further out on the frontier, independent pilots are often the only people keeping freight and vital supplies moving.\
	<br><br> \
	Independent ships use a wide variety of names, many of which are as unusual and eclectic as their crews."
	history = ""
	work = "everything under the sun"
	headquarters = "N/A"
	motto = "N/A"
	autogenerate_destination_names = TRUE //force random dest generation

	ship_prefixes = list("ISV" = "a general", "IEV" = "a prospecting", "IEC" = "a prospecting", "IFV" = "a bulk freight", "ITV" = "a passenger transport", "ITC" = "a just-in-time delivery", "IPV" = "a patrol", "IHV" = "a bounty hunting", "ICC" = "an escort", "IMV" = "a mining", "IPS" = "an interplanetary shipping")
	//ship names: blank, because we use the universal list
	//ship_names = list()

//SPACE LAW
/datum/lore/organization/other/sysdef
	name = "System Defense Force"
	short_name = "SDF"
	acronym = "SDF"
	desc = "Localized militias are used to secure systems throughout inhabited space, but are especially common on the frontier; by levying and maintaining these militia forces, larger governments can use their primary fleets (like the USDF) for more important matters and smaller ones can give travellers in their space some peace of mind given the ever-present threat of pirates and vox marauders whilst also helping cut down on smuggling (narcotic substances remain as popular in this century as they have throughout the last few millennia). System Defense Forces tend to be fairly poorly trained and modestly equipped compared to genuine military fleets, but are more than capable of contending with equally ramshackle pirate vessels and can generally stall greater threats long enough for reinforcements to arrive. They're also typically responsible for most search-and-rescue operations in their system.\
	<br><br>\
	SDF ships are traditionally named after various forms of historical weaponry; as their founding members tend to be veterans of other SDF services which used this system, this tradition has slowly propagated.\
	<br><br>\
	Common SDF ship designations include;<br>\
	SDF = System Defense Fleet (General)<br>\
	SDV/SDB = System Defense Vessel/Boat<br>\
	SAR = Search And Rescue (Emergency Services)<br>\
	SDT = System Defense Tender (Mobile Refuel & Resupply)<br>\
	SDJ = Prisoner Transport"
	history = ""
	work = "local security"
	headquarters = ""
	motto = "Serve, Protect, Survive"
	autogenerate_destination_names = FALSE //don't add extra destinations to our pool, or else we leave the system which makes no sense

	org_type = "system defense"
	ship_prefixes = list ("SDB" = "an escort", "SDF" = "an escort", "SDV" = "an escort", "SAR" = "a search and rescue", "SDT" = "a resupply", "SDJ" = "a prisoner transport") //b = boat, f = fleet (generic), v = vessel, t = tender
	//ship names: weapons, particularly medieval and renaissance melee and pre-gunpowder ranged weapons
	ship_names = list(
			"Sword",
			"Saber",
			"Cutlass",
			"Scimitar",
			"Broadsword",
			"Katar",
			"Shamshir",
			"Flyssa",
			"Kaskara",
			"Khopesh",
			"Tachi",
			"Shashka",
			"Epee",
			"Estoc",
			"Longsword",
			"Katana",
			"Odachi",
			"Baselard",
			"Gladius",
			"Kukri",
			"Pick",
			"Mattock",
			"Hatchet",
			"Machete",
			"Seax",
			"Axe",
			"Tomahawk",
			"Labrys",
			"Masakari",
			"Parashu",
			"Sagaris",
			"Francisca",
			"Stiletto",
			"Tanto",
			"Pugio",
			"Cinquedea",
			"Katar",
			"Dirk",
			"Dagger",
			"Maul",
			"Mace",
			"Flail",
			"Morningstar",
			"Shillelagh",
			"Cudgel",
			"Truncheon",
			"Hammer",
			"Arbalest",
			"Ballista",
			"Catapult",
			"Trebuchet",
			"Longbow",
			"Pike",
			"Javelin",
			"Glaive",
			"Halberd",
			"Scythe",
			"Spear",
			"Guisarme",
			"Billhook"
			)
	destination_names = list(
			"the outer system",
			"the inner system",
			"Waypoint Alpha",
			"Waypoint Beta",
			"Waypoint Gamma",
			"Waypoint Delta",
			"Waypoint Epsilon",
			"Waypoint Zeta",
			"Waypoint Eta",
			"Waypoint Theta",
			"Waypoint Iota",
			"Waypoint Kappa",
			"Waypoint Lambda",
			"Waypoint Mu",
			"Waypoint Nu",
			"Waypoint Xi",
			"Waypoint Omicron",
			"Waypoint Pi",
			"Waypoint Rho",
			"Waypoint Sigma",
			"Waypoint Tau",
			"Waypoint Upsilon",
			"Waypoint Phi",
			"Waypoint Chi",
			"Waypoint Psi",
			"Waypoint Omega",
			"System Defense Control",
			"an SDF correctional facility",
			"an SDF processing center",
			"an SDF supply depot",
			"an SDF Rapid Response Hub",
			"an SDF outpost"
			)

/datum/lore/organization/gov/elysia
	name = "The Elysian Colonies"
	short_name = "Elysia"
	acronym = "ECS"
	desc = "The Elysian Colonies, located spinwards from the Commonwealth, are a disunited bunch of \
				vanity states, utopia projects and personal autocracies, whose only unifying characteristic is \
				a general disregard of 'normal' social conventions of Humanity as well as their inherent desire \
				to keep to their ways, in which cases they do sometimes unite to fight off an outside threat. \
				The Elysian Colonies are one of the few places where true slavery is not only accepted, but sadly also \
				rather commonplace if you go to the wrong worlds. Not that they don't internally have at least a dozen would-be liberators."
	history = ""
	work = "fracturous vanity colonies"
	headquarters = ""
	motto = ""

	org_type = "government"
	ship_prefixes = list("ECS-M" = "a military", "ECS-T" = "a special transport", "ECS-D" = "a diplomatic")	//The Special Transport is SLAAAAVES. but let's not advertise that openly.
	ship_names = list(
			"Bring Me Wine!",
			"I Can't Believe You",
			"More Wives Your Grace?",
			"Daddy Bought Me This",
			"What Do You Mean It's Unethical",
			"Libertine Ideals",
			"The True Free",
			"Unbound",
			"Per My Last Email",
			"Media Illiterate",
			"Sovereign Citizen",
			"Antidisestablishmentarianism",
			"No Man Shackled",
			"All Men Shackled",
			"All Women Shackled",
			"All Hermaphrodites Shackled",
			"You Know We Just Shackle Anyone",
			"Nobody Deserves Shackles",
			"Debt Slavery Is Ethical",
			"Fashioned After Tradition",
			"Scurvy Builds Character",
			"Sic Vic Pacem",
			"Cultivate This",
			"We Demand Self-Governance",
			"A Thousand Cultures",
			"There Is a Character Limit?",
			"Slave Galley I",
			"The Memes of Production",
			"Mine's Bigger",
			"Liberace",
			"Orion Drive Enthusiast",
			"Ship of Theseus LXIXCDXX",
			"The Unconquered CCXXII"
			)
	destination_names = list(
			"Cygnus",
			"The Ultra Dome of Brutal Kill Death",
			"Sanctum",
			"Infernum",
			"The Most Esteemed Estates of Fred Fredson, Heir of the Fred Throne and All its illustrious Fredpendencies",
			"Priory Melana",
			"The Clone Pits of Meridiem Five",
			"Forward Base Mara Alpha",
			"a liberation intervention",
			"a nav bouy within Cygnus Space",
			"an Elysians-only refuel outpost",
			"to a killer party the Fredperor is holding right now"
			)

/datum/lore/organization/gov/altevian_hegemony
	name = "The Altevian Hegemony"
	short_name = "Altevian Hegemony"
	acronym = "AH"
	desc = "The Altevians are a space-faring race of rodents that resemble Earth-like rats. \
				They do not have a place they call home in terms of a planet, and instead have massive multiple-kilometer-long colony-ships \
				that are constantly on the move and typically keep operations outside of known populated systems to minimize potential conflicts over resources. \
				Their primary focus is trade and salvage operations, and their ships can be expected to be seen around both densely populated and empty systems for their work."
	history = ""
	work = "salvage and trade operators"
	headquarters = "AH-CV Migrant"
	motto = ""
	org_type = "spacer"

	ship_prefixes = list("AH-DV" = "a diplomatic", "AH-EV" = "an exploration", "AH-FV" = "a cargo", "AH-SV" = "a research", "AH-TV" = "a colony-transporter", "AH-RV" = "a response", "AH-MV" = "a medical")
	ship_names = list(
			"Platinum",
			"Warson",
			"Mane",
			"Holland",
			"Arauz",
			"Diamond",
			"Gold",
			"Steam",
			"Boiler",
			"Slip",
			"Lavender",
			"Wheel",
			"Stuntson",
			"Desto",
			"Palos",
			"Matterson",
			"Mill",
			"Smoke",
			"Squeson",
			"Rabion",
			"Strikedown",
			"Cluster",
			"Raling",
			"Archaeologist",
			"Beaker"
			)
	destination_names = list(
			"the AH-CV Migrant flagship",
			"one of our research colony-ships",
			"the AH-CV Lotus",
			"the AH-CV Anvil",
			"the AH-CV Generations",
			"the AH-CV Galley",
			"the AH-CV Prosperity",
			"the AH-CV Kitsap",
			"the AH-CV Diamondback",
			"one of our colony-ships",
			"one of our production fleets"
			)

//////////////////////////////////////////////////////////////////////////////////

// Military
/datum/lore/organization/mil/usdf
	name = "United Solar Defense Force"
	short_name = "USDF"
	acronym = "USDF"
	desc = "The USDF is the dedicated military force of the Commonwealth, originally formed by the United Nations. USDF ships are responsible for securing the major traffic lanes between Commonwealth member systems, as well as protecting them from threats that are too great for local SDF units to handle. Despite nominally being a 'Defense Force', a lot of dubious incidents and several notable firebrands within the USDF mean that the Fleet is considered by some to be the galaxy\'s eight-hundred-pound gorilla; it does whatever it wants whenever it wants, and there really isn\'t anything you (or anyone else, even the Commonwealth itself) can do about it. Thankfully a coalition of moderates and Commonwealth loyalists have so far managed to keep the hardliners from getting away with too much, at least for the time being."
	history = ""
	work = "peacekeeping and piracy suppression"
	headquarters = "Paris, Earth"
	motto = "Si Vis Pacem Para Bellum" //if you wish for peace, prepare for war
	autogenerate_destination_names = TRUE

	org_type = "military"
	ship_prefixes = list ("USDF" = "a classified")
	ship_names = list(
			"Aphrodite",
			"Apollo",
			"Ares",
			"Artemis",
			"Athena",
			"Demeter",
			"Dionysus",
			"Hades",
			"Hephaestus",
			"Hera",
			"Hermes",
			"Hestia",
			"Poseidon",
			"Zeus",
			"Achlys",
			"Aether",
			"Aion",
			"Ananke",
			"Chaos",
			"Chronos",
			"Erebus",
			"Eros",
			"Gaia",
			"Hemera",
			"Hypnos",
			"Nemesis",
			"Nyx",
			"Phanes",
			"Pontus",
			"Tartarus",
			"Thalassa",
			"Thanatos",
			"Uranus",
			"Coeus",
			"Crius",
			"Cronus",
			"Hyperion",
			"Iapetus",
			"Mnemosyne",
			"Oceanus",
			"Phoebe",
			"Rhea",
			"Tethys",
			"Theia",
			"Themis",
			"Asteria",
			"Astraeus",
			"Atlas",
			"Aura",
			"Clymene",
			"Dione",
			"Helios",
			"Selene",
			"Eos",
			"Epimetheus",
			"Eurybia",
			"Eurynome",
			"Lelantos",
			"Leto",
			"Menoetius",
			"Metis",
			"Ophion",
			"Pallas",
			"Perses",
			"Prometheus",
			"Styx"
			)
	destination_names = list(
			"USDF HQ",
			"a USDF staging facility on the edge of Commonwealth territory",
			"a USDF supply depot",
			"a USDF rally point",
			"a USDF forward base",
			"a USDF repair facility",
			"a USDF shipyard in Sol",
			"a classified location"
			)

/datum/lore/organization/mil/pcrc
	name = "Proxima Centauri Risk Control"
	short_name = "Proxima Centauri"
	acronym = "PCRC"
	desc = "Not a whole lot is known about the private security company known as PCRC, but it is known that they're irregularly contracted by the larger TSCs for certain delicate matters. Much of the company's inner workings are shrouded in mystery, and most citizens have never even heard of them. Amongst those who do know of them, they enjoy fairly good PR for a private security group, especially when compared to SAARE."
	history = ""
	work = "risk control and private security"
	headquarters = "Proxima Centauri"
	motto = ""
	autogenerate_destination_names = TRUE

	org_type = "military"
	ship_prefixes = list("PCRC" = "a private security")
	//law/protection terms
	ship_names = list(
			"Detective",
			"Constable",
			"Inspector",
			"Judge",
			"Adjudicator",
			"Magistrate",
			"Marshal",
			"Sheriff",
			"Deputy",
			"Warden",
			"Guardian",
			"Defender",
			"Peacemaker",
			"Peacekeeper",
			"Arbiter",
			"Justice",
			"Order",
			"Jury",
			"Inspector",
			"Bluecoat",
			"Gendarme",
			"Gumshoe",
			"Patrolman",
			"Sentinel",
			"Shield",
			"Aegis",
			"Auditor",
			"Monitor",
			"Investigator",
			"Agent",
			"Prosecutor",
			"Sergeant"
			)

	destination_names = list(
			"PCRC HQ, in Proxima Centauri",
			"a PCRC training installation",
			"a PCRC supply depot"
			)

//I'm covered in beeeeeeees!
/datum/lore/organization/mil/hive
	name = "HIVE Security"
	short_name = "HIVE"
	acronym = "HVS"
	desc = "HIVE Security is a merging of several much smaller freelance companies, and operates throughout civilized space. Unlike some companies, it operates no planetside facilities whatsoever, opting instead for larger flotillas that are serviced by innumerable smallcraft. As with any PMC there's no small amount of controversy surrounding them, but they try to keep their operations cleaner than their competitors. They're fairly well known for running 'mercy' operations, which are low-cost no-strings-attached contracts for those in dire need."
	history = ""
	work = "mercenary contractors"
	headquarters = ""
	motto = "Strength in Numbers"
	autogenerate_destination_names = TRUE

	org_type = "military"
	ship_prefixes = list("HPF" = "a secure freight", "HPT" = "a training", "HPS" = "a logistics", "HPV" = "a patrol", "HPH" = "a bounty hunting", "HPX" = "an experimental", "HPC" = "a command", "HPI" = "a mercy")
	//animals, preferably predators, all factual/extant critters
	ship_names = list(
			"Wolf",
			"Bear",
			"Eagle",
			"Condor",
			"Falcon",
			"Hawk",
			"Kestrel",
			"Shark",
			"Fox",
			"Weasel",
			"Mongoose",
			"Bloodhound",
			"Rhino",
			"Tiger",
			"Leopard",
			"Panther",
			"Cheetah",
			"Lion",
			"Vulture",
			"Piranha",
			"Crocodile",
			"Alligator",
			"Recluse",
			"Tarantula",
			"Scorpion",
			"Orca",
			"Coyote",
			"Jackal",
			"Hyena",
			"Hornet",
			"Wasp",
			"Sealion",
			"Viper",
			"Cobra",
			"Sidewinder",
			"Asp",
			"Python",
			"Anaconda",
			"Krait",
			"Diamondback",
			"Mamba",
			"Fer de Lance",
			"Keelback",
			"Adder",
			"Constrictor",
			"Boa",
			"Moray",
			"Taipan",
			"Rattlesnake"
			)
	destination_names = list(
			"the HIVE Command fleet",
			"a HIVE patrol fleet",
			"a HIVE flotilla",
			"a HIVE training fleet",
			"a HIVE logistics fleet"
			)
			//some basics, padded with autogen

CAPABILITIES(/datum/lore/organization)
	per_type(nameof(ship_names), PROC_REF(build_ship_names), copy_on_write = TRUE)

/datum/lore/organization/proc/build_ship_names() as /list /*returns: list(text)*/
	return list(
				"Scout",
				"Beacon",
				"Signal",
				"Freedom",
				"Liberty",
				"Enterprise",
				"Glory",
				"Axiom",
				"Eternal",
				"Harmony",
				"Light",
				"Discovery",
				"Endeavour",
				"Explorer",
				"Swift",
				"Dragonfly",
				"Ascendant",
				"Tenacious",
				"Pioneer",
				"Surveyor",
				"Haste",
				"Radiant",
				"Luminous",
				"Calypso",
				"Eclipse",
				"Maverick",
				"Polaris",
				"Northstar",
				"Orion",
				"Odyssey",
				"Relentless",
				"Valor",
				"Zodiac",
				"Avenger",
				"Defiant",
				"Dauntless",
				"Interceptor",
				"Providence",
				"Thunderchild",
				"Defender",
				"Ranger",
				"River",
				"Jubilee",
				"Gumdrop",
				"Spider",
				"Columbia",
				"Eagle",
				"Intrepid",
				"Aquarius",
				"Kitty Hawk",
				"Antares",
				"Falcon",
				"Casper",
				"Orion",
				"Columbia",
				"Atlantis",
				"Enterprise",
				"Challenger",
				"Pathfinder",
				"Buran",
				"Aldrin",
				"Armstrong",
				"Tranquility",
				"Nostrodamus",
				"Soyuz",
				"Cosmos",
				"Sputnik",
				"Belka",
				"Strelka",
				"Gagarin",
				"Shepard",
				"Tereshkova",
				"Leonov",
				"Vostok",
				"Apollo",
				"Mir",
				"Titan",
				"Serenity",
				"Andiamo",
				"Aurora",
				"Phoenix",
				"Wayward Phoenix",
				"Lucky",
				"Raven",
				"Valkyrie",
				"Halcyon",
				"Nakatomi",
				"Cutlass",
				"Unicorn",
				"Sheepdog",
				"Arcadia",
				"Gigantic",
				"Goliath",
				"Pequod",
				"Poseidon",
				"Venture",
				"Evergreen",
				"Natal",
				"Maru",
				"Djinn",
				"Witch",
				"Wolf",
				"Lone Star",
				"Grey Fox",
				"Dutchman",
				"Sultana",
				"Siren",
				"Venus",
				"Anastasia",
				"Rasputin",
				"Stride",
				"Suzaku",
				"Hathor",
				"Dream",
				"Gaia",
				"Ibis",
				"Progress",
				"Olympic",
				"Venture",
				"Brazil",
				"Tiger",
				"Hedgehog",
				"Potemkin",
				"Fountainhead",
				"Sinbad",
				"Esteban",
				"Mumbai",
				"Shanghai",
				"Madagascar",
				"Kampala",
				"Bangkok",
				"Emerald",
				"Guo Hong",
				"Shun Kai",
				"Fu Xing",
				"Zhenyang",
				"Da Qing",
				"Rascal",
				"Flamingo",
				"Jackal",
				"Andromeda",
				"Ferryman",
				"Panchatantra",
				"Nunda",
				"Fortune",
				"New Dawn",
				"Fionn MacCool",
				"Red Bird",
				"Star Rat",
				"Cwn Annwn",
				"Morning Swan",
				"Black Cat",
				"Challenger",
				"Freshly Baked",
				"Citrus Punch",
				"Made With Real Fruit",
				"Big D",
				"Shaken, Not Stirred",
				"Stirred, Not Shaken",
				"Neither Shaken Nor Stirred",
				"Shaken And Stirred",
				"Freedom Ain't Free",
				"Pay It Forward",
				"All Expenses Paid",
				"Tanstaafl", /* There Ain't No Such Thing As A Free Lunch */
				"Hold My Beer",
				"Das Bootleg",
				"Unplanned Lithobraking Incident",
				"Unknown Accelerant",
				"Mildly Flammable",
				"Wave Goodbye",
				"Hugh Mann",
				"Hugh Anner",
				"Savage Chicken",
				"Homestead",
				"Peacekeeper",
				"Eminent Domain",
				"Clear Sky",
				"Midnight Light",
				"Daedalus",
				"Redline",
				"Wild Dog",
				"Black Eagle",
				"Sovereign Citizen",
				"Event Horizon",
				"Monte Carlo",
				"Ace of Spades",
				"Dead Man's Hand",
				"Big Blind",
				"Royal Flush",
				"Full House",
				"Wildcard",
				"Wild Card",
				"Blackjack",
				"Three of a Kind",
				"Three's Company",
				"Know When To Fold 'Em",
				"Icebreaker",
				"Megalith",
				"Agnus Dei",
				"Picasso",
				"Spirit of Alliance",
				"Surrounded By Idiots",
				"Honk If You Can Read This",
				"Terms And Conditions May Apply",
				"Personal Space Invader",
				"Sufficient Velocity",
				"Credible Deniability",
				"Incredible Deniability",
				"Crucible",
				"Empire of the Tyrants",
				"Nostromo",
				"Dance Like You Mean It",
				"Birthday Suit",
				"Sinking Feeling",
				"No Refunds",
				"No Solicitors",
				"Dream of Independence",
				"Tunguska",
				"Kugelblitz",
				"Supermassive Black Hole",
				"Knight of Cydonia",
				"Guiding Light",
				"Unnatural Selection",
				"Stockholm Syndrome",
				"False King",
				"Bombshell",
				"End of Everything",
				"One and Only",
				"Walking Disaster",
				"Wild World",
				"Two-Body Problem",
				"Instrument of Violence",
				"Entropic Whisper",
				"Cash and Prizes",
				"Crash Course",
				"Wheel of Fortune",
				"Little Light",
				"Leave Only Footprints",
				"Dead Man's Tale",
				"The Next Big Thing",
				"Some Disassembly Required",
				"Some Assembly Required",
				"Just Read The Manual",
				"Spoiler Alert",
				"Bad News",
				"Lucky Pants",
				"No Hard Feelings",
				"Waste Not, Want Not",
				"Beowulf",
				"Inheritor",
				"Anthropocene Denier",
				"Bonaventure",
				"Nothing Ventured",
				"Go West",
				"Once Upon A Time",
				"Don't Worry About It",
				"Bygones Be",
				"Just Capital",
				"Delight",
				"Valdez",
				"Pioneer",
				"Antilles",
				"Explorer",
				"Number Crunch",
				"Until Dawn",
				"Pistols at Dawn",
				"Right Side",
				"Merchant Prince",
				"Merchant Princess",
				"Merchant King",
				"Merchant Queen",
				"Merchant's Pride",
				"Golden Son",
				"Trade Law",
				"Onward",
				"Wanderer",
				"Rocky Start",
				"Downtown",
				"Risk Reward",
				"Culture Shock",
				"Ambition",
				"Vigor",
				"Vigilant",
				"Courageous",
				"Profit Vanguard",
				"Free Market",
				"Market Speculation",
				"Banker's Dozen",
				"Adventure",
				"Profiteer",
				"Wrong Side",
				"Final Notice",
				"Tax Man",
				"Ferryman",
				"Hangman",
				"Cattlecar",
				"Runtime Error",
				"For Sale, Cheap",
				"Starfarer",
				"Drifter",
				"Windward",
				"Hostile Takeover",
				"Tax Loop",
				"Fortune's Fancy",
				"Fortuna",
				"Inside Outside",
				"Galley",
				"Constellation",
				"Delta-V Deficiency",
				"Dromedarii",
				"Golden Hand",
				"White Company",
				"Haggler",
				"Rendezvous",
				"Two For Flinching",
				"Uninvited Guest",
				"Iconoclast",
				"Bluespace Tourist",
				"Fortunate Son",
				"Unfortunate Son",
				"Hazard Pay"
				)
