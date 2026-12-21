/**
 * Cratearr compat shim for `next/image`: a plain <img> (images are already
 * proxied/cached by the backend). `fill` maps to absolute full-size positioning.
 */
import React, { forwardRef } from 'react';

export type ImageLoader = (p: {
  src: string;
  width: number;
  quality?: number;
}) => string;

export interface ImageProps extends Omit<
  React.ImgHTMLAttributes<HTMLImageElement>,
  'src' | 'loading'
> {
  src: string | { src: string };
  alt: string;
  fill?: boolean;
  unoptimized?: boolean;
  priority?: boolean;
  loader?: ImageLoader;
  quality?: number;
  placeholder?: string;
  loading?: 'lazy' | 'eager';
}

const Image = forwardRef<HTMLImageElement, ImageProps>(function Image(
  {
    src,
    alt,
    fill,
    unoptimized: _u,
    priority,
    loader,
    quality,
    placeholder: _p,
    loading,
    style,
    width,
    ...rest
  },
  ref
) {
  let url = typeof src === 'string' ? src : src.src;
  if (loader) url = loader({ src: url, width: Number(width) || 0, quality });
  return (
    <img
      ref={ref}
      src={url}
      alt={alt}
      width={fill ? undefined : width}
      loading={priority ? 'eager' : (loading ?? 'lazy')}
      decoding="async"
      style={
        fill
          ? {
              position: 'absolute',
              inset: 0,
              width: '100%',
              height: '100%',
              ...style,
            }
          : style
      }
      {...rest}
    />
  );
});

export default Image;
