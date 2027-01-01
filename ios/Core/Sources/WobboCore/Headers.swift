// Made by design/headers/make.mjs, along with the drawings.

public struct Header: Sendable, Identifiable {
    public let name, title, group: String
    let words: String
    public var id: String { name }
    init(_ name: String, _ title: String, _ group: String, _ words: String) { (self.name, self.title, self.group, self.words) = (name, title, group, words) }

    /** Whether every word is in its name or what it is about. */
    public func fits(_ text: String) -> Bool { startsWords("\(title) \(group) \(words)", wordsOf(text)) }
}

public let allHeaders = [
    Header("hills", "Hills", "Places", "home countryside nature landscape sun"),
    Header("mountains", "Mountains", "Places", "alps hiking climbing adventure goals"),
    Header("forest", "Forest", "Places", "woods trees nature walk camping"),
    Header("waves", "Waves", "Places", "sea ocean water boat sailing holiday summer"),
    Header("beach", "Beach", "Places", "holiday summer vacation palm sun sea"),
    Header("desert", "Desert", "Places", "cactus sand western dry"),
    Header("garden", "Garden", "Places", "flowers plants spring yard outside"),
    Header("city", "City", "Places", "town buildings office skyline street"),
    Header("stars", "Night", "Places", "stars moon sky dream sleep evening"),
    Header("space", "Space", "Places", "planets rocket stars science future"),
    Header("winter", "Winter", "Places", "snow christmas cold skiing holidays"),
    Header("camping", "Camping", "Places", "tent fire outdoors adventure trip"),
    Header("road", "Road trip", "Places", "car van travel drive vacation"),
    Header("balloons", "Balloons", "Places", "hot air flying dream adventure sky"),
    Header("kitchen", "Kitchen", "Themes", "cooking food recipes dinner"),
    Header("home", "Living room", "Themes", "house home sofa interior furniture"),
    Header("work", "Desk", "Themes", "work office job computer business"),
    Header("paper", "To-do lists", "Themes", "paper notes planning checklist writing"),
    Header("books", "Books", "Themes", "reading study school library learning"),
    Header("code", "Code", "Themes", "programming computer software development tech"),
    Header("groceries", "Groceries", "Themes", "shopping supermarket food market store"),
    Header("coffee", "Coffee", "Themes", "cafe break breakfast tea"),
    Header("travel", "Travel", "Themes", "holiday trip airplane suitcase flight vacation"),
    Header("music", "Music", "Themes", "guitar band concert instruments song"),
    Header("sport", "Sports", "Themes", "ball fitness gym training tennis soccer basketball"),
    Header("bikes", "Cycling", "Themes", "bike bicycle ride commute"),
    Header("party", "Party", "Themes", "birthday celebration cake balloons"),
    Header("gifts", "Gifts", "Themes", "presents wishlist christmas birthday"),
    Header("pets", "Pets", "Themes", "cat dog animals vet"),
    Header("kids", "Toys", "Themes", "kids children baby play"),
    Header("games", "Games", "Themes", "play dice board video gaming"),
    Header("art", "Art", "Themes", "painting drawing creative design craft hobby"),
    Header("tools", "Tools", "Themes", "diy repair building renovation garage hardware"),
    Header("cleaning", "Cleaning", "Themes", "chores laundry household tidy washing"),
    Header("health", "Health", "Themes", "doctor medicine care wellbeing fitness"),
    Header("money", "Money", "Themes", "finance savings budget bills taxes"),
    Header("planning", "Calendar", "Themes", "schedule dates agenda planning event"),
    Header("confetti", "Confetti", "Patterns", "pattern party fun"),
    Header("dots", "Dots", "Patterns", "pattern polka simple calm"),
    Header("bubbles", "Bubbles", "Patterns", "pattern circles soft calm"),
    Header("rings", "Rings", "Patterns", "pattern circles retro"),
    Header("scales", "Scales", "Patterns", "pattern waves japanese sea"),
    Header("stripes", "Stripes", "Patterns", "pattern diagonal lines simple"),
    Header("zigzag", "Zigzag", "Patterns", "pattern chevron lines retro"),
    Header("triangles", "Triangles", "Patterns", "pattern geometric modern"),
    Header("hexagons", "Honeycomb", "Patterns", "pattern hexagons bees geometric"),
    Header("tiles", "Tiles", "Patterns", "pattern arches bathroom geometric"),
    Header("mosaic", "Mosaic", "Patterns", "pattern squares blocks pixels"),
    Header("terrazzo", "Terrazzo", "Patterns", "pattern stone modern"),
    Header("squiggles", "Squiggles", "Patterns", "pattern memphis nineties fun"),
    Header("leaves", "Leaves", "Patterns", "pattern plants nature botanical jungle"),
    Header("rays", "Rays", "Patterns", "pattern sunburst sun retro"),
    Header("contours", "Contours", "Patterns", "pattern map lines topographic calm"),
    Header("ribbons", "Ribbons", "Patterns", "pattern waves flowing soft abstract"),
    Header("plaid", "Plaid", "Patterns", "pattern tartan picnic cloth"),
]
public let headers = Dictionary(uniqueKeysWithValues: allHeaders.map { ($0.name, $0) })
