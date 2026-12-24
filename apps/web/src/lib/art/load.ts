// The live 3D objects in the look in use. Each look is its own chunk, loaded only when asked for.
import { art } from './style.svelte';

export const loadLogo = () => (art.current === 'crystal' ? import('./crystal/logo') : art.current === 'dots' ? import('./dots/logo') : art.current === 'acrylic' ? import('./acrylic/logo') : import('$lib/home/logo-scene'));
export const loadField = () => (art.current === 'crystal' ? import('./crystal/field') : art.current === 'dots' ? import('./dots/field') : art.current === 'acrylic' ? import('./acrylic/field') : import('$lib/home/hero-field'));
export const loadPieces = () => (art.current === 'crystal' ? import('./crystal/pieces') : art.current === 'dots' ? import('./dots/pieces') : art.current === 'acrylic' ? import('./acrylic/pieces') : import('$lib/subscription/art'));
export const loadGift = () => (art.current === 'crystal' ? import('./crystal/gift') : art.current === 'dots' ? import('./dots/gift') : art.current === 'acrylic' ? import('./acrylic/gift') : import('$lib/campaigns/gift-art'));
export const loadBanner = () => (art.current === 'crystal' ? import('./crystal/banner') : art.current === 'dots' ? import('./dots/banner') : art.current === 'acrylic' ? import('./acrylic/banner') : import('$lib/profile/banner-scene'));
