import {
  Entity,
  PrimaryGeneratedColumn,
  Column,
  CreateDateColumn,
  UpdateDateColumn,
  Index,
  ManyToOne,
  JoinColumn,
} from 'typeorm';
import { TierInterestRate } from './tier-interest-rate.entity';

/**
 * Tracks each user's current interest rate tier based on their balance.
 * Updated whenever balance changes significantly.
 */
@Entity('user_balance_tiers')
@Index(['user_account'])
@Index(['tier_id'])
export class UserBalanceTier {
  @PrimaryGeneratedColumn('uuid')
  id: string;

  /** Stellar account address */
  @Column({ type: 'varchar', unique: true })
  user_account: string;

  /** Current tier ID */
  @Column({ type: 'uuid' })
  tier_id: string;

  @ManyToOne(() => TierInterestRate, { eager: true })
  @JoinColumn({ name: 'tier_id' })
  tier: TierInterestRate;

  /** User's current balance (in stroops) at time of tier assignment */
  @Column({ type: 'varchar' })
  current_balance: string;

  /** Effective bonus APY from this tier */
  @Column({ type: 'numeric', precision: 10, scale: 4 })
  effective_bonus_apy: string;

  /** Effective rate multiplier from this tier */
  @Column({ type: 'numeric', precision: 10, scale: 4 })
  effective_multiplier: string;

  /** When the user reached this tier */
  @Column({ type: 'timestamptz' })
  tier_reached_at: Date;

  /** Previous tier ID (for tracking upgrades/downgrades) */
  @Column({ type: 'uuid', nullable: true })
  previous_tier_id: string | null;

  /** Days in current tier */
  @Column({ type: 'integer', default: 0 })
  days_in_tier: number;

  @CreateDateColumn()
  created_at: Date;

  @UpdateDateColumn()
  updated_at: Date;
}
