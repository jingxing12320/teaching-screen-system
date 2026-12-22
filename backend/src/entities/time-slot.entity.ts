import { Entity, PrimaryGeneratedColumn, Column, ManyToOne } from 'typeorm';
import { ReservationActivity } from './reservation-activity.entity';
@Entity()
export class TimeSlot {
  @PrimaryGeneratedColumn()
  id: number;

  @ManyToOne(() => ReservationActivity)
  activity: ReservationActivity; // 属于哪个预约活动

  @Column()
  dayOfWeek: number; // 星期几 (1-5)

  @Column()
  periodStr: string; // 节次描述，如 "第1-4节"或"下午14:00-16:00"

  @Column({ default: 0 })
  voteCount: number; // 第一轮的得票数（缓存字段，方便排序）

  @Column({ default: false })
  isTop5: boolean; // 核心标识：是否成功晋级最终的 Top 5 黄金时间段

  @Column({ default: 0 })
  currentBooked: number; // 当前已被预约（抽签+抢课）成功的人数
}