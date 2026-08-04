import { FeatureSection } from "@/components/public/FeatureSection";
import { Hero } from "@/components/public/Hero";
import { ProjectStatusSection } from "@/components/public/ProjectStatusSection";

export function LandingPage() {
  return (
    <>
      <Hero />
      <FeatureSection />
      <ProjectStatusSection />
    </>
  );
}
