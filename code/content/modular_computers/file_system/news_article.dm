// /data/ files store data in string format.
// They don't contain other logic for now.
/datum/computer_file/data/news_article
	filetype = "XNML"
	filename = "Unknown News Entry"
	block_size = 5000 		// Results in smaller files
	do_not_edit = 1			// Editing the file breaks most formatting due to some HTML tags not being accepted as input from average user.
	var/server_file_path 	/* File path to HTML file that will be loaded on server start. Example: '/news_articles/space_magazine_1.html'. Use the /news_articles/ folder! */ //: /file|text|null
	var/archived			/* Set to 1 for older stuff */ //: num|null
	var/cover				/* filename of cover. */ //: text|null

/datum/computer_file/data/news_article/New(load_from_file = 0 as num)
	..()
	if(server_file_path && load_from_file)
		stored_data = file2text(server_file_path)
	calculate_size()

// NEWS DEFINITIONS BELOW THIS LINE

/datum/computer_file/data/news_article/starfire/year_2564
	filename = "Starfire Report: Year 2564"
	server_file_path = 'news_articles/starfire_report_2564.html'

/datum/computer_file/data/news_article/starfire/year_2565
	filename = "Starfire Report: Year 2565"
	server_file_path = 'news_articles/starfire_report_2565.html'

// End
