import { useEffect, useState } from "react";

const MOBILE_BREAKPOINT_PX = 768;
const WIDE_DESKTOP_BREAKPOINT_PX = 1280;

function detectAndroidUserAgent(): boolean {
  if (typeof navigator === "undefined") return false;
  return /android/i.test(navigator.userAgent);
}

function getWindowWidth(): number {
  if (typeof window === "undefined") return 1080;
  return window.innerWidth;
}

export interface PlatformInfo {
  isAndroid: boolean;
  isMobile: boolean;
  isWideDesktop: boolean;
}

export function usePlatform(): PlatformInfo {
  const [isAndroid] = useState<boolean>(() => detectAndroidUserAgent());
  const [width, setWidth] = useState<number>(() => getWindowWidth());

  useEffect(() => {
    const handleResize = () => {
      setWidth(getWindowWidth());
    };
    window.addEventListener("resize", handleResize);
    return () => window.removeEventListener("resize", handleResize);
  }, []);

  const isMobile = isAndroid || width < MOBILE_BREAKPOINT_PX;

  return {
    isAndroid,
    isMobile,
    isWideDesktop: !isAndroid && width >= WIDE_DESKTOP_BREAKPOINT_PX,
  };
}
