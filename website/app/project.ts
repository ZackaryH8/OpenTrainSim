// Addresses and facts that more than one page uses.

export const SITE = "https://opentrainsim.co.uk";
export const REPO = "https://github.com/ZackaryH8/OpenTrainSim";
export const COMPAT = "https://github.com/ZackaryH8/OpenTrainSim-compat";
export const DISCORD = "https://discord.gg/9tQWc7UnmR";
export const file = (path: string) => `${REPO}/blob/master/${path}`;

const newest = `${REPO}/releases/latest/download`;

/** GitHub sends these to the newest build, so they never need changing here. */
export const DOWNLOADS = {
  windows: `${newest}/OpenTrainSim-windows-x64.zip`,
  linux: `${newest}/OpenTrainSim-linux-x64.tar.gz`,
  macArm: `${newest}/OpenTrainSim-macos-arm64.zip`,
  macIntel: `${newest}/OpenTrainSim-macos-x64.zip`,
};
