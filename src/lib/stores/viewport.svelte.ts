import { MediaQuery } from "svelte/reactivity";

const mobileQuery = new MediaQuery("(max-width: 639px)", false);
const compactQuery = new MediaQuery("(max-width: 1023px)", false);

export const viewport = {
  get isMobile() {
    return mobileQuery.current;
  },
  get isCompact() {
    return compactQuery.current;
  },
};
