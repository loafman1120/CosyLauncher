app-title = CosyLauncher
nav-home = Launch
nav-downloads = Downloads
nav-settings = Settings
nav-more = More
version-settings = Version settings
version-selection = Select version
catalog-missing-directory = The default game directory could not be found
catalog-loading = Looking for game versions…
catalog-failed = The game directory could not be read
catalog-issues = { $count ->
    [one] Found one issue. Some versions may be unavailable
   *[other] Found { $count } issues. Some versions may be unavailable
    }
catalog-empty = No game versions found
language = Language

## Community requests
access-denied = Access denied. Check authorization or distribution rights
rate-limit = Too many requests. Try again later
request-failed = Network request failed. Try again later
cancelled = Cancelled
file-exists = A file with this name already exists. It was left unchanged
integrity = File verification failed
directory-unavailable = Directory unavailable. Check permissions and free space
select-local = Select a local version first
resource-unavailable = Could not read resource details
curse-key = No CurseForge API key configured. Try Modrinth
no-results = No matching resources found
no-files = No files available for these results
directory-missing = Could not locate the game directory
preparing-file = Preparing { $name }
transfer-progress = Received { $received } MiB · File size { $total } MiB · { $name }
download-complete = Download complete · { $name } · { $path }

## Search and downloads
kind-pack = Modpacks
kind-data = Data packs
kind-resource = Resource packs
kind-shader = Shaders
category-optimization = Optimization
category-decoration = Decoration
category-library = Libraries
category-adventure = Adventure
category-equipment = Equipment
category-food = Food
category-magic = Magic
category-mobs = Mobs
category-storage = Storage
category-technology = Technology
category-transportation = Transport
category-worldgen = World generation
category-utility = Utilities
category-game-mechanics = Game mechanics
category-management = Management
category-social = Social
category-economy = Economy
category-minigame = Minigames
category-cursed = Cursed
just-now = Just now
hours-ago = { $count ->
    [one] { $count } hour ago
   *[other] { $count } hours ago
    }
days-ago = { $count ->
    [one] { $count } day ago
   *[other] { $count } days ago
    }
all = All
cancel-download = Cancel
loading = Loading…
load-more = Load more
retry = Retry
vanilla = Vanilla
community = Community
resources = Resources
search-kind = Search { $title }
name = Name
source = Source
version = Version
type = Type
search = Search
reset = Reset filters
save-downloads = Save to downloads in the game directory
website = Website
copy-name = Copy name
download = Download
restricted = Restricted
version-hint = All (or enter a version)

## Versions
folders = Folders
game-folder = Game folder
add-import = Add or import
new-folder = Create a .minecraft folder
add-folder = Add existing folder
import-pack = Import modpack
local-versions = Local versions ({ $count })
overview = Overview
modify = Modify
manage-mods = Mods
export = Export
personalize = Personalize
icon = Icon
auto = Auto
category = Group
rename = Rename
edit-description = Edit description
favorite = Add to favorites
shortcuts = Shortcuts
version-folder = Version folder
saves-folder = Saves folder
mods-folder = Mods folder
screenshots-folder = Screenshots
advanced = Advanced
export-script = Export script
repair = Repair files
delete-version = Delete version

## Accounts
credential-store = Credential store unavailable. Unlock it or restart and try again
auth-expired = Authorization missing or expired. Sign in again
credential-long = Credential exceeds system capacity
credential-invalid = Invalid credential. Check the system credential store
forget-failed = Could not forget account. Try again
profile-mismatch = Profile mismatch. Forget the current account first
renew-failed = Session renewal failed. Try again
login-records = Could not access sign-in records. Check settings
client-id = Configure the Microsoft client ID
public-client = Enable public client flows in Azure
xbox-profile = Create an Xbox profile first
xbox-family = Check Xbox family restrictions
xbox-auth = Xbox authorization failed. Check account settings
no-license = This account has no Java Edition license
no-profile = Create a Java Edition profile on the official site first
code-expired = Device code expired. Try again
auth-declined = Microsoft authorization declined
denied-code = Microsoft denied the device code request (403)
denied-device = Microsoft denied device authorization (403)
denied-refresh = Microsoft denied session renewal (403)
denied-xbox = Xbox Live denied sign-in (403)
denied-xsts = Xbox XSTS denied authorization (403)
denied-login = Minecraft denied sign-in (403). Check that the client ID is approved for the Minecraft Java API
denied-store = Minecraft denied the store entitlement request (403)
denied-profile = Minecraft denied the profile request (403)
denied-license = Minecraft denied the license request (403)
app-registration = Check app registration and public client settings
login-network = Sign-in request failed. Check the network and retry
login-failed = Sign-in failed. Try again
online = Online
offline = Offline
temporary-login = This session only · { $error }
sign-in-again = Sign in again
retry-forget = Retry removal
enter-code = Enter the device code on the Microsoft page
restoring = Restoring sign-in…
renewing = Renewing session…
forgetting = Removing sign-in records…
fetching-code = Getting device code…
cancel-login = Cancel sign-in
forget = Forget account

## Settings and help
other = Other
launch-options = Launch options
isolation = Version isolation
isolate-all = Isolate all versions
window-title = Game window title
default = Default
custom-info = Custom text
visibility = Launcher visibility
keep-open = Keep open after launch
priority = Process priority
normal = Normal (balanced)
window-size = Window size
memory = Memory allocation
guides = Guides
auto-memory = Automatic
custom-memory = Custom
optimize-memory = Optimize memory before launching
used-memory = Memory in use
game-memory = Game allocation
no-help = No matching help topics
help = Help
credits = About & credits
toolbox = Toolbox
feedback = Feedback
vote = Feature voting
help-search = Search help
tutorials = Minecraft tutorials
tutorials-summary = Community-written Minecraft tutorials
pack-guide = Creating modpacks
pack-summary = Launcher features for modpack authors
resource-guide = Installing resources
resource-summary = How to install mods, saves, resource packs and shaders
sponsor-guide = Sponsorship and beta testing
sponsor-summary = Sponsor benefits and beta testing information
minecraft-summary = Game help and resources.
glossary = Glossary
glossary-summary = Common terms and questions.
launcher = Launcher
launcher-summary = How to use CosyLauncher.

## Game sessions
launch-game = Launch game
preparing = Preparing…
running = Game running
restart = Relaunch
java-missing = Java { $major } not found
login-required = Sign in again
invalid-name = Invalid offline name
files-invalid = Game files missing, damaged or unreadable
invalid-version = Invalid version or launch arguments
incompatible = Incompatible with this system
spawn-failed = Could not start Java
worker-failed = Could not get launch status
exit-code = Game exited with code { $code }
interrupted = Game process interrupted

## Vanilla installation
install-cancelled = Installation cancelled
version-conflict = Version directory conflict. Check local versions
timeout = Connection timed out. Try again
download-failed = Download failed. Check the network and retry
verify-failed = Verification failed. Try again
install-io = Cannot access the game folder. Check permissions and disk space
install-incompatible = This version is incompatible with your system
worker-stopped = Background task stopped unexpectedly
manifest-invalid = Could not parse the version or asset manifest
no-directory = Game directory not found
fetching-versions = Loading official versions…
versions-empty = The official version list is empty
versions-failed = Could not load versions · { $error }
install-success = Installed { $id } and refreshed local versions
refresh-failed = Installed { $id } but could not refresh local versions
vanilla-title = Vanilla Minecraft
latest-version = Latest version
release-group = Releases
snapshot-group = Previews
old-group = Old versions
april-fools-group = April Fools
official = Official versions · { $path }
cancelling = Cancelling
installing = Installing
install-progress = { $label } { $id } · { $done }/{ $total } files complete · { $received } MiB received
cancel-install = Cancel
release = Release
snapshot = Snapshot
old-beta = Old Beta
old-alpha = Old Alpha
installed = Installed
install = Install

## Formatting and logs
language-name = English
kind-mod = Mods
instance = Minecraft { $version }
instance-loader = Minecraft { $version }, { $loader }
transfer-error = { $error } · { $name }
install-error = { $id } · { $error }
log-start = Starting CosyLauncher
log-scan = Game directory scan failed
log-running = Game process started
log-exit = Game process exited
compact-small = { $value }K
compact-large = { $value }M
compact-billion = { $value }B

settings-title = { version-settings } - { $name }
current-version = { $name } · { $version }
target-folder = { $name } · { $folder }
fabric = Fabric
forge = Forge
neoforge = NeoForge
quilt = Quilt
curseforge = CurseForge
modrinth = Modrinth
minecraft = Minecraft

## Demo data
category-interface = Interface
demo-fabric-api = Shared interfaces and core features for Fabric mods.
demo-sodium = Optimizes chunk rendering for higher frame rates and smoother gameplay.
demo-iris-shaders = Load shader packs and adjust lighting, water and shadows.
demo-mod-menu = View installed mods and their settings in the game.
demo-appleskin = Shows hunger and saturation values in food tooltips.
category-shader = Shaders
